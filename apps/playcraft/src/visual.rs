//! The moving pictures under a song. All show the sound that is heard right now.

use crate::future::Future;
use crate::science::Science;
use crate::theme::stage;
use eframe::egui::{self, epaint, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use pc_core::colours::Colours;
use pc_core::config::Look;
use pc_core::spectrum::{self, Source};
use pc_media::engine::Engine;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

/// Lowest and highest pitch of the spectrum in Hz. Ten octaves, so the bands of the
/// equalizer lie exactly in the middle of each.
pub const PITCH: (f32, f32) = (22.1, 22.1 * 1024.0);
const LINES: usize = 10;
/// Rows of the mountains, and how long one takes to the next place.
const ROWS: usize = 18;
const ROW_SECONDS: f32 = 0.12;
const RIDGE: usize = 96;
/// The mountains in 3D: rows and columns of the net, and seconds per row.
const DEEP: usize = 40;
const WIDE: usize = 72;
const DEEP_SECONDS: f32 = 0.1;
/// Ranges of pitch that each have their own direction.
const BANDS: usize = 30;
/// How long a dot of the stage leaves a trace, and how often it is set.
const TRACE: f32 = 1.4;
const TRACE_STEP: f32 = 0.045;
pub const LIGHT: Color32 = Color32::from_rgb(240, 255, 251);

/// Levels per pitch now. Nothing while nothing plays.
fn heard(engine: Option<&Engine>, n: usize) -> Vec<f32> {
    match engine.map(|e| e.heard(spectrum::SIZE)) {
        Some(s) if !s.is_empty() => spectrum::levels(&s, n, PITCH.0, PITCH.1),
        _ => vec![0.0; n],
    }
}

/// How much of the way to a new value is done after `dt` seconds.
pub fn ease(dt: f32, seconds: f32) -> f32 {
    1.0 - (-dt / seconds).exp()
}

/// How loud it is for the lines, 0 to 1: the peak of the last 40 ms against the usual
/// peak of this song, so quiet songs swing as well.
fn swing(engine: Option<&Engine>, usual: &mut f32, dt: f32) -> f32 {
    let s = engine.map_or(Vec::new(), |e| e.heard_both(1920));
    if s.is_empty() {
        return 0.0;
    }
    let peak = s.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
    if *usual == 0.0 {
        *usual = peak;
    }
    *usual += (peak - *usual) * ease(dt, 1.0);
    let v = peak / (*usual * 2.5 + 0.01);
    (v * 1.8).min(1.0).sqrt()
}

/// Levels rise quickly but softly and sink slowly. True while they still move.
pub fn animate(bars: &mut Vec<f32>, engine: Option<&Engine>, n: usize, dt: f32) -> bool {
    sink(bars, &heard(engine, n), 0.8, dt.min(0.1))
}

/// `fall` is the way down in a second.
fn sink(bars: &mut Vec<f32>, new: &[f32], fall: f32, dt: f32) -> bool {
    bars.resize(new.len(), 0.0);
    let up = ease(dt, 0.07);
    for (b, v) in bars.iter_mut().zip(new) {
        *b = if v > b {
            *b + (v - *b) * up
        } else {
            v.max(*b - fall * dt)
        };
    }
    bars.iter().any(|b| *b > 0.0)
}

pub fn paint_bars(p: &egui::Painter, r: Rect, bars: &[f32], gap: f32) {
    let w = r.width() / bars.len().max(1) as f32;
    for (i, v) in bars.iter().enumerate() {
        let x = r.left() + (i as f32 + gap / 2.0) * w;
        let h = (r.height() * v).max(2.0);
        let b = Rect::from_min_max(
            Pos2::new(x, r.bottom() - h),
            Pos2::new(x + w * (1.0 - gap), r.bottom()),
        );
        p.rect_filled(
            b,
            2.0,
            stage::line().lerp_to_gamma(stage::accent(), (0.25 + v).min(1.0)),
        );
    }
}

/// A thin line with soft edges as part of a mesh, so later fields can hide it.
pub fn thread(m: &mut epaint::Mesh, a: (Pos2, Color32), b: (Pos2, Color32)) {
    let across = (b.0 - a.0).normalized().rot90() * 1.1;
    let base = m.vertices.len() as u32;
    for (q, c) in [a, b] {
        m.colored_vertex(q - across, Color32::TRANSPARENT);
        m.colored_vertex(q, c);
        m.colored_vertex(q + across, Color32::TRANSPARENT);
    }
    for k in [base, base + 1] {
        m.add_triangle(k, k + 1, k + 3);
        m.add_triangle(k + 1, k + 3, k + 4);
    }
}

pub fn word(p: &egui::Painter, at: Pos2, side: Align2, text: &str) -> Rect {
    p.text(at, side, text, FontId::proportional(12.0), stage::muted())
}

/// Dark to light for levels from 0 to 1.
fn tint(t: f32) -> Color32 {
    if t < 0.65 {
        stage::line().lerp_to_gamma(stage::accent(), t.max(0.0) / 0.65)
    } else {
        stage::accent().lerp_to_gamma(LIGHT, ((t - 0.65) / 0.35).min(1.0))
    }
}

/// A point of a net, how near it is and how loud.
pub type Knot = (Pos2, f32, f32);

#[derive(Default)]
pub struct Visual {
    look: Look,
    levels: Vec<f32>,
    /// Highest level of each column and for how long it still stays there.
    peaks: Vec<(f32, f32)>,
    /// Earlier levels, the newest first, and the time since that one.
    rows: VecDeque<Vec<f32>>,
    age: f32,
    /// Moves the lines up and down and turns the head.
    phase: f32,
    /// Usual peak of the song, for the lines.
    usual: f32,
    /// Where the pitches come from, calmed down.
    places: Vec<Source>,
    /// Earlier places of the stage: point, level, age.
    traces: VecDeque<(Vec2, f32, f32)>,
    /// How the user has turned and zoomed each of the looks in 3D.
    views: [Stand; Look::ALL.len()],
    /// The one of the look on the screen.
    turn: Vec2,
    science: Science,
    future: Future,
}

/// Turned sideways and tipped, zoomed, moved on the screen.
#[derive(Clone, Copy)]
struct Stand {
    turn: Vec2,
    zoom: f32,
    shift: Vec2,
}

impl Default for Stand {
    fn default() -> Stand {
        Stand {
            turn: Vec2::ZERO,
            zoom: 1.0,
            shift: Vec2::ZERO,
        }
    }
}

impl Visual {
    pub fn clear(&mut self) {
        *self = Visual {
            look: self.look,
            views: self.views,
            science: std::mem::take(&mut self.science),
            ..Visual::default()
        };
    }

    /// Pulling with the mouse turns the looks in 3D.
    pub fn pull(&mut self, look: Look, by: Vec2) {
        let turn = &mut self.views[look as usize].turn;
        turn.x = (turn.x + by.x * 0.008).rem_euclid(TAU);
        turn.y = (turn.y + by.y * 0.006).clamp(-0.6, 1.1);
    }

    /// Ctrl and the wheel zoom at the mouse.
    pub fn zoom(&mut self, look: Look, r: Rect, notches: f32, mouse: Pos2) {
        let v = &mut self.views[look as usize];
        let zoom = (v.zoom * 1.15f32.powf(notches)).clamp(1.0, 8.0);
        let from = mouse - r.center();
        v.shift = from - (from - v.shift) * (zoom / v.zoom);
        v.zoom = zoom;
        // the picture never leaves its place
        let most = r.size() * (zoom - 1.0) / 2.0;
        v.shift = v.shift.clamp(-most, most);
    }

    pub fn is_reset(&self, look: Look) -> bool {
        let v = &self.views[look as usize];
        v.turn == Vec2::ZERO && v.zoom == 1.0
    }

    pub fn reset(&mut self, look: Look) {
        self.views[look as usize] = Stand::default();
    }

    pub fn is_3d(look: Look) -> bool {
        matches!(look, Look::Head | Look::Terrain)
            || look.is_measure()
            || (look.is_future() && look != Look::Stream)
    }

    /// The values of a measurement in words.
    pub fn measured(&self) -> &str {
        &self.science.text
    }

    #[cfg(feature = "uitest")]
    pub fn told(&self) -> String {
        self.future.told()
    }

    #[cfg(feature = "uitest")]
    pub fn loudest(&self) -> f32 {
        self.levels.iter().fold(0.0, |a, b| a.max(*b))
    }

    /// The scale of pitches fits below this look.
    pub fn has_scale(look: Look) -> bool {
        matches!(look, Look::Bars | Look::Dots | Look::Mountains)
    }

    /// These need more height than a spectrum.
    pub fn is_tall(look: Look) -> bool {
        matches!(look, Look::Circle | Look::Stream) || Visual::is_3d(look)
    }

    /// Draws one look and moves it on by `dt` seconds. `ground` is the colour behind
    /// it at a height. True while it still moves after the sound has stopped.
    pub fn show(
        &mut self,
        p: &egui::Painter,
        r: Rect,
        (look, colours): (Look, Colours),
        engine: Option<&Engine>,
        (dt, mouse): (f32, Option<Pos2>),
        ground: impl Fn(f32) -> Color32,
    ) -> bool {
        let dt = dt.min(0.1);
        if self.look != look {
            self.clear();
            self.look = look;
        }
        let place = r;
        let stand = self.views[look as usize];
        self.turn = stand.turn;
        let r = Rect::from_center_size(r.center() + stand.shift, r.size() * stand.zoom);
        let near;
        let p = if stand.zoom > 1.0 {
            near = p.with_clip_rect(place.expand2(Vec2::new(20.0, 12.0)));
            &near
        } else {
            p
        };
        match look {
            Look::Bars => {
                let n = if r.width() > 700.0 { 80 } else { 40 };
                let moves = animate(&mut self.levels, engine, n, dt);
                paint_bars(p, r, &self.levels, 0.3);
                moves
            }
            Look::Lines => self.lines(p, r, engine, dt),
            Look::Mountains => self.mountains(p, r, &heard(engine, RIDGE), dt, ground),
            Look::Terrain => self.terrain(p, r, &heard(engine, WIDE), dt, colours),
            Look::Dots => {
                let size = (r.height() / 16.0).clamp(7.0, 11.0);
                let n = (r.width() / size).max(1.0) as usize;
                self.dots(p, r, &heard(engine, n), dt)
            }
            Look::Head => {
                let moves = self.listen(engine, dt);
                self.head(p, r, dt);
                moves
            }
            Look::Circle => {
                let moves = self.listen(engine, dt);
                self.circle(p, r);
                moves
            }
            Look::Stage => {
                let moves = self.listen(engine, dt);
                self.stage(p, r, dt) || moves
            }
            _ if look.is_future() => {
                let turn = (self.turn, dt);
                self.future.show(p, (r, place), look, engine, turn)
            }
            _ => {
                let s = &mut self.science;
                s.show(p, r, (look, colours), engine, self.turn, mouse);
                // stands still as soon as the music does
                false
            }
        }
    }

    /// Follows the places of the sound. True while there is something to see.
    fn listen(&mut self, engine: Option<&Engine>, dt: f32) -> bool {
        let new = match engine.map(|e| e.heard_both(spectrum::SIZE)) {
            Some(s) if !s.is_empty() => spectrum::sources(&s, BANDS, PITCH.0, PITCH.1),
            _ => vec![Source::default(); BANDS],
        };
        self.places.resize(BANDS, Source::default());
        let (turn, up) = (ease(dt, 0.25), ease(dt, 0.08));
        for (p, n) in self.places.iter_mut().zip(new) {
            // a silent band keeps its direction while it sinks
            if n.level > 0.0 {
                p.side += (n.side - p.side) * turn;
                p.front += (n.front - p.front) * turn;
            }
            p.level = if n.level > p.level {
                p.level + (n.level - p.level) * up
            } else {
                n.level.max(p.level - 0.8 * dt)
            };
        }
        self.levels = self.places.iter().map(|p| p.level).collect();
        self.levels.iter().any(|v| *v > 0.0)
    }

    /// How loud it is from a direction, 0 to 1. `up` counts deep notes as coming from
    /// below and high ones from above.
    fn loud(&self, at: [f32; 3], up: bool) -> f32 {
        let mut sum = 0.0;
        for (i, s) in self.places.iter().enumerate() {
            let sure = s.side.hypot(s.front).min(1.0);
            let high = if up {
                (i as f32 / (BANDS - 1) as f32 - 0.5) * 1.9
            } else {
                0.0
            };
            let turn = s.side.atan2(s.front);
            let from = [turn.sin() * high.cos(), high.sin(), turn.cos() * high.cos()];
            let near: f32 = from.iter().zip(at).map(|(a, b)| a * b).sum();
            let there = (6.0 * (near - 1.0)).exp();
            // sound without a direction comes from all sides
            sum += s.level.powi(3) * (sure * there + (1.0 - sure) * 0.25);
        }
        1.0 - (-sum * if up { 2.2 } else { 1.0 }).exp()
    }

    /// A net around the listener, seen from behind and above, so left is left. It
    /// bulges where the sound comes from.
    fn head(&mut self, p: &egui::Painter, r: Rect, dt: f32) {
        if self.levels.iter().any(|v| *v > 0.0) {
            self.phase += dt;
        }
        let size = r.height().min(r.width()) * 0.29;
        let middle = r.center() + Vec2::new(0.0, r.height() * 0.05);
        let (ys, yc) = ((self.phase * 0.35).sin() * 0.45 - self.turn.x).sin_cos();
        let (ps, pc) = (0.5 + self.turn.y).clamp(-0.4, 1.5).sin_cos();
        // x right, y up, z to the front; gives the point and how near it is
        let see = |v: [f32; 3]| {
            let (x, d) = (v[0] * yc + v[2] * ys, v[0] * ys - v[2] * yc);
            let (y, near) = (v[1] * pc - d * ps, v[1] * ps + d * pc);
            let k = size * 4.0 / (4.0 - near);
            (middle + Vec2::new(x * k, -y * k), near)
        };
        const ROUND: usize = 36;
        const HIGH: usize = 12;
        let net: Vec<Vec<Knot>> = (0..=HIGH)
            .map(|i| {
                let (s, c) = (PI * (i as f32 / HIGH as f32 - 0.5)).sin_cos();
                (0..ROUND)
                    .map(|j| {
                        let (a, b) = (TAU * j as f32 / ROUND as f32).sin_cos();
                        let at = [a * c, s, b * c];
                        let v = self.loud(at, true);
                        let (q, near) = see(at.map(|x| x * (1.0 + 0.6 * v)));
                        (q, near, v)
                    })
                    .collect()
            })
            .collect();
        let mut threads = Vec::new();
        for i in 0..HIGH {
            for j in 0..ROUND {
                let a = net[i][j];
                if i > 0 {
                    threads.push((a, net[i][(j + 1) % ROUND]));
                }
                if j % 2 == 0 {
                    threads.push((a, net[i + 1][j]));
                }
            }
        }
        threads.sort_by(|a, b| (a.0 .1 + a.1 .1).total_cmp(&(b.0 .1 + b.1 .1)));
        let behind = threads.partition_point(|t| t.0 .1 + t.1 .1 < 0.0);
        let draw = |part: &[(Knot, Knot)], seen: f32| {
            for (a, b) in part {
                let v = (a.2 + b.2) / 2.0;
                let c = tint(0.3 + 0.75 * v).gamma_multiply((seen + 0.6 * v).min(1.0));
                p.line_segment([a.0, b.0], Stroke::new(0.8 + 0.9 * v, c));
            }
        };
        draw(&threads[..behind], 0.45);

        // the head, longer than wide
        let ball = |s: f32, c: f32, a: f32, b: f32| see([a * c * 0.42, s * 0.56, b * c * 0.5]).0;
        let skin = Stroke::new(0.9_f32, stage::muted().gamma_multiply(0.75));
        for i in 1..8 {
            let (s, c) = (PI * (i as f32 / 8.0 - 0.5)).sin_cos();
            let ring = (0..=32).map(|j| (TAU * j as f32 / 32.0).sin_cos());
            p.add(Shape::line(
                ring.map(|(a, b)| ball(s, c, a, b)).collect(),
                skin,
            ));
        }
        for j in 0..8 {
            let (a, b) = (PI * j as f32 / 8.0).sin_cos();
            let ring = (0..=32).map(|i| (TAU * i as f32 / 32.0).sin_cos());
            p.add(Shape::line(
                ring.map(|(s, c)| ball(s, c, a, b)).collect(),
                skin,
            ));
        }
        let bright = Stroke::new(1.5_f32, LIGHT);
        for side in [-1.0, 1.0] {
            let ear = (0..=16).map(|j| {
                let (s, c) = (TAU * j as f32 / 16.0).sin_cos();
                see([side * 0.44, s * 0.13, c * 0.08]).0
            });
            p.add(Shape::line(ear.collect(), bright));
        }
        let nose = [[0.0, 0.1, 0.48], [0.0, -0.06, 0.64], [0.0, -0.1, 0.48]];
        p.add(Shape::line(nose.map(|v| see(v).0).to_vec(), bright));
        draw(&threads[behind..], 0.3);
        for (at, name) in [([-1.75, 0.0, 0.0], "L"), ([1.75, 0.0, 0.0], "R")] {
            word(p, see(at).0, Align2::CENTER_CENTER, name);
        }
    }

    /// The listener from above, with the sound around him.
    fn circle(&self, p: &egui::Painter, r: Rect) {
        let c = r.center();
        let whole = r.height().min(r.width()) * 0.5 - 16.0;
        let inner = whole * 0.42;
        for k in [0.42, 0.71, 1.0] {
            p.circle_stroke(c, whole * k, Stroke::new(1.0_f32, stage::line()));
        }
        const N: usize = 120;
        let way: Vec<(Vec2, f32)> = (0..=N)
            .map(|i| {
                let (s, k) = (TAU * i as f32 / N as f32).sin_cos();
                (Vec2::new(s, -k), self.loud([s, 0.0, k], false))
            })
            .collect();
        for (part, seen) in [(1.0, 0.3), (0.6, 0.45)] {
            let mut m = epaint::Mesh::default();
            for (d, v) in &way {
                let col = tint(0.45 + 0.5 * v).gamma_multiply(seen);
                m.colored_vertex(c + *d * inner, col);
                m.colored_vertex(c + *d * (inner + (whole - inner) * v * part), col);
            }
            for k in (0..N as u32).map(|k| k * 2) {
                m.add_triangle(k, k + 1, k + 2);
                m.add_triangle(k + 1, k + 2, k + 3);
            }
            p.add(m);
        }
        let edge = way
            .iter()
            .map(|(d, v)| c + *d * (inner + (whole - inner) * v));
        p.add(Shape::line(edge.collect(), Stroke::new(1.6_f32, tint(0.8))));

        let h = inner * 0.62;
        let line = Stroke::new(1.4_f32, stage::muted());
        let nose = [(-0.2, -0.9), (0.0, -1.22), (0.2, -0.9)];
        let nose = nose.map(|(x, y)| c + Vec2::new(x, y) * h).to_vec();
        p.add(Shape::convex_polygon(nose, stage::line(), line));
        for side in [-0.84, 0.84] {
            p.add(Shape::Ellipse(epaint::EllipseShape {
                center: c + Vec2::new(side * h, 0.0),
                radius: Vec2::new(0.15, 0.28) * h,
                fill: stage::line(),
                stroke: line,
            }));
        }
        p.add(Shape::Ellipse(epaint::EllipseShape {
            center: c,
            radius: Vec2::new(0.8, 1.0) * h,
            fill: stage::line(),
            stroke: line,
        }));
        for (d, at, name) in [
            (Vec2::new(0.0, -1.0), Align2::CENTER_BOTTOM, "Front"),
            (Vec2::new(0.0, 1.0), Align2::CENTER_TOP, "Back"),
            (Vec2::new(-1.0, 0.0), Align2::RIGHT_CENTER, "L"),
            (Vec2::new(1.0, 0.0), Align2::LEFT_CENTER, "R"),
        ] {
            word(p, c + d * (whole + 3.0), at, name);
        }
    }

    /// Left and right as in the room, deep notes below and high ones above.
    fn stage(&mut self, p: &egui::Painter, r: Rect, dt: f32) -> bool {
        for (k, at, name) in [
            (0.0, Align2::LEFT_TOP, "Left"),
            (0.25, Align2::CENTER_TOP, ""),
            (0.5, Align2::CENTER_TOP, "Middle"),
            (0.75, Align2::CENTER_TOP, ""),
            (1.0, Align2::RIGHT_TOP, "Right"),
        ] {
            let x = egui::lerp(r.x_range(), k);
            let c = stage::line().gamma_multiply(if k == 0.5 { 1.0 } else { 0.5 });
            p.vline(x, r.y_range(), Stroke::new(1.0_f32, c));
            word(p, Pos2::new(x, r.bottom() + 4.0), at, name);
        }
        let inside = r.shrink2(Vec2::new(16.0, 10.0));
        let place = |v: Vec2| {
            Pos2::new(
                egui::lerp(inside.x_range(), v.x),
                egui::lerp(inside.bottom()..=inside.top(), v.y),
            )
        };
        let now: Vec<(Vec2, f32)> = self
            .places
            .iter()
            .enumerate()
            .map(|(i, s)| {
                // the angle is even over the stage, the share of power is not
                let x = 0.5 + s.side.clamp(-1.0, 1.0).asin() / PI;
                (Vec2::new(x, i as f32 / (BANDS - 1) as f32), s.level)
            })
            .collect();
        for t in &mut self.traces {
            t.2 += dt;
        }
        while self.traces.front().is_some_and(|t| t.2 > TRACE) {
            self.traces.pop_front();
        }
        self.age += dt;
        if self.age >= TRACE_STEP {
            self.age %= TRACE_STEP;
            let heard = now.iter().filter(|n| n.1 > 0.12);
            self.traces.extend(heard.map(|n| (n.0, n.1, 0.0)));
        }
        let big = (r.height() / 15.0).clamp(6.0, 14.0);
        for (at, v, age) in &self.traces {
            let left = 1.0 - age / TRACE;
            let c = stage::accent().gamma_multiply(0.16 * v * left);
            p.circle_filled(place(*at), 2.0 + big * 1.5 * v * left, c);
        }
        for (at, v) in now.iter().filter(|n| n.1 > 0.02) {
            p.circle_filled(place(*at), 1.0 + big * v * v, tint(0.35 + 0.65 * v));
        }
        !self.traces.is_empty()
    }

    /// Thin lines that swing in place: time changes only the height, never the form.
    fn lines(&mut self, p: &egui::Painter, r: Rect, engine: Option<&Engine>, dt: f32) -> bool {
        let new = swing(engine, &mut self.usual, dt);
        self.levels.resize(1, 0.0);
        let level = &mut self.levels[0];
        // up within a tenth of a second, down much slower
        *level += (new - *level) * ease(dt, if new > *level { 0.12 } else { 0.4 });
        let level = *level;
        let moves = level > 0.004;
        if moves {
            self.phase += dt * 4.0;
        }
        let form =
            |x: f32| x.sin() * 0.5 + (x * 2.13 + 1.7).sin() * 0.3 + (x * 4.7 + 0.3).sin() * 0.2;
        // a very high place would turn the lines into needles
        let most = (r.height() * 0.5 - 4.0).min(r.width() * 0.24);
        let steps = (r.width() / 3.0).max(1.0) as usize;
        for j in (0..LINES).rev() {
            let turn = j as f32 * 0.9;
            let share = level * (1.0 - j as f32 * 0.08) + 0.012;
            let high = most * share * (self.phase + turn * 0.5).sin();
            let shape: Vec<f32> = (0..=steps)
                .map(|i| {
                    let u = i as f32 / steps as f32;
                    let hull = (u * PI).sin().powi(2);
                    hull * ((u * 9.0 + turn).sin() * 0.6 + form(u * 6.0 + turn) * 0.6)
                })
                .collect();
            // each line uses the whole height
            let top = shape.iter().fold(0.001f32, |m, v| m.max(v.abs()));
            let points: Vec<Pos2> = shape
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    let x = r.left() + r.width() * i as f32 / steps as f32;
                    Pos2::new(x, r.center().y + k / top * high)
                })
                .collect();
            let c = [stage::accent(), LIGHT, Color32::from_rgb(138, 125, 255)][j % 3];
            let wide: f32 = if j == 0 { 1.4 } else { 0.9 };
            p.add(Shape::line(
                points.clone(),
                Stroke::new(wide + 4.0, c.gamma_multiply(0.10)),
            ));
            p.add(Shape::line(
                points,
                Stroke::new(wide, c.gamma_multiply(0.9)),
            ));
        }
        moves
    }

    /// The last second as ridges behind each other, now in front.
    fn mountains(
        &mut self,
        p: &egui::Painter,
        r: Rect,
        new: &[f32],
        dt: f32,
        ground: impl Fn(f32) -> Color32,
    ) -> bool {
        let moves = sink(&mut self.levels, new, 0.9, dt);
        self.age += dt;
        while self.age >= ROW_SECONDS {
            self.age -= ROW_SECONDS;
            self.rows.push_front(self.levels.clone());
        }
        self.rows.truncate(ROWS);
        let moves = moves || self.rows.iter().flatten().any(|v| *v > 0.0);
        let lead = self.age / ROW_SECONDS;
        let old = self.rows.iter().enumerate().rev();
        let old = old.map(|(i, row)| (row, (i as f32 + lead) / ROWS as f32));
        for (row, back) in old.chain([(&self.levels, 0.0)]) {
            let near = (1.0 - back).clamp(0.0, 1.0);
            let foot = r.top() + r.height() * (0.34 + 0.66 * near);
            let inset = r.width() * 0.13 * (1.0 - near);
            let high = r.height() * (0.2 + 0.36 * near);
            let (left, right) = (r.left() + inset, r.right() - inset);
            let line: Vec<Pos2> = row
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let x = egui::lerp(left..=right, i as f32 / (RIDGE - 1) as f32);
                    Pos2::new(x, foot - v * high)
                })
                .collect();
            // hides the ridges behind it
            let mut m = epaint::Mesh::default();
            for q in &line {
                m.colored_vertex(*q, ground(q.y));
                m.colored_vertex(Pos2::new(q.x, foot), ground(foot));
            }
            for k in (0..line.len() as u32 - 1).map(|k| k * 2) {
                m.add_triangle(k, k + 1, k + 2);
                m.add_triangle(k + 1, k + 2, k + 3);
            }
            p.add(m);
            // the last ones fade away
            let seen = (near * 3.0).min(1.0) * (0.35 + 0.65 * near);
            let c = tint(0.25 + 0.55 * near).gamma_multiply(seen);
            p.add(Shape::line(line, Stroke::new(0.8 + 0.7 * near, c)));
        }
        moves
    }

    /// The last two seconds as a net in 3D that can be turned: pitch from left to
    /// right, now in front.
    fn terrain(
        &mut self,
        p: &egui::Painter,
        r: Rect,
        new: &[f32],
        dt: f32,
        colours: Colours,
    ) -> bool {
        sink(&mut self.levels, new, 1.0, dt);
        self.age += dt;
        while self.age >= DEEP_SECONDS {
            self.age -= DEEP_SECONDS;
            self.rows.push_front(self.levels.clone());
        }
        self.rows.truncate(DEEP);
        let moves = self.rows.iter().flatten().any(|v| *v > 0.0);
        let lead = self.age / DEEP_SECONDS;

        // half of the ground, wider in a wide window
        let half = (r.width() / r.height() * 0.5).clamp(1.0, 2.4);
        const TOP: f32 = 0.75;
        let (ys, yc) = (0.25 - self.turn.x).sin_cos();
        let (ps, pc) = (0.6 + self.turn.y).clamp(0.05, 1.5).sin_cos();
        // x right, y up, z towards the viewer; gives the point and how near it is
        let see = |x: f32, y: f32, z: f32| {
            let (x, z) = (x * yc + z * ys, z * yc - x * ys);
            let (y, near) = (y * pc - z * ps, y * ps + z * pc);
            let k = 8.0 / (8.0 - near);
            (Pos2::new(x * k, -y * k), near)
        };
        // the whole box always fits into the place
        let mut space = Rect::NOTHING;
        for i in 0..8 {
            let end = |bit: i32, a: f32, b: f32| if i & bit == 0 { a } else { b };
            space.extend_with(see(end(1, -half, half), end(2, 0.0, TOP), end(4, -1.0, 1.0)).0);
        }
        let k = (r.width() / space.width()).min(r.height() / space.height());
        let put = |q: Pos2| r.center() + (q - space.center()) * k;

        let flat = vec![0.0; WIDE];
        let rows = std::iter::once((&self.levels, 0.0)).chain((0..DEEP).map(|i| {
            let back = ((i as f32 + lead) / DEEP as f32).min(1.0);
            (self.rows.get(i).unwrap_or(&flat), back)
        }));
        let net: Vec<Vec<Knot>> = rows
            .map(|(row, back)| {
                // the far end sinks into the ground instead of breaking off
                let last = ((1.0 - back) * 6.0).min(1.0);
                row.iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let x = egui::lerp(-half..=half, i as f32 / (WIDE - 1) as f32);
                        let v = v * last;
                        let (q, near) = see(x, v.powf(1.4) * TOP, 1.0 - 2.0 * back);
                        (put(q), near, v)
                    })
                    .collect()
            })
            .collect();
        let mut fields: Vec<(f32, usize, usize)> = Vec::with_capacity(DEEP * WIDE);
        for i in 0..net.len() - 1 {
            for j in 0..WIDE - 1 {
                let near = net[i][j].1 + net[i + 1][j + 1].1;
                fields.push((near, i, j));
            }
        }
        fields.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let tone = |v: f32| {
            let [r, g, b] = colours.at(v);
            Color32::from_rgb(r, g, b)
        };
        let mut m = epaint::Mesh::default();
        for (_, i, j) in fields {
            let c = [net[i][j], net[i][j + 1], net[i + 1][j + 1], net[i + 1][j]];
            let base = m.vertices.len() as u32;
            for (q, _, v) in c {
                m.colored_vertex(q, stage::deep().lerp_to_gamma(tone(v), (v * 1.1).min(0.8)));
            }
            m.add_triangle(base, base + 1, base + 2);
            m.add_triangle(base, base + 2, base + 3);
            for (a, b) in [(c[0], c[1]), (c[0], c[3])] {
                let col = |v: f32| stage::line().lerp_to_gamma(tone((v + 0.18).min(1.0)), v.sqrt());
                thread(&mut m, (a.0, col(a.2)), (b.0, col(b.2)));
            }
        }
        p.add(m);
        moves
    }

    /// Rows of lamps, the highest one of each column stays on for a moment.
    fn dots(&mut self, p: &egui::Painter, r: Rect, new: &[f32], dt: f32) -> bool {
        let moves = sink(&mut self.levels, new, 0.8, dt);
        let n = self.levels.len();
        self.peaks.resize(n, (0.0, 0.0));
        let step = r.width() / n as f32;
        let rows = (r.height() / step).max(1.0) as usize;
        let mut high = false;
        for (i, (v, (top, stay))) in self.levels.iter().zip(&mut self.peaks).enumerate() {
            if *v >= *top {
                (*top, *stay) = (*v, 0.6);
            } else if *stay > 0.0 {
                *stay -= dt;
            } else {
                *top = (*top - 0.7 * dt).max(*v);
            }
            high |= *top > 0.0;
            let lit = (v * rows as f32).round() as usize;
            let mark = (*top * rows as f32).round() as usize;
            for k in 0..rows {
                let t = k as f32 / rows as f32;
                let c = if k + 1 == mark {
                    LIGHT
                } else if k < lit {
                    tint(0.4 + 0.5 * t)
                } else {
                    stage::line().gamma_multiply(0.35)
                };
                let at = Vec2::new((i as f32 + 0.5) * step, -(k as f32 + 0.5) * step);
                p.circle_filled(r.left_bottom() + at, step * 0.34, c);
            }
        }
        moves || high
    }
}
