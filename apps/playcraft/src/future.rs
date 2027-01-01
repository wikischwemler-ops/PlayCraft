//! Futuristic looks of the music. They follow the sound softly, glide to a stop when
//! it is paused and then stand still, so what they show can be read.

use crate::theme::stage;
use crate::visual::{ease, word, LIGHT, PITCH};
use eframe::egui::{self, epaint, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use pc_core::config::Look;
use pc_core::harmony::{self, Chords};
use pc_core::signal;
use pc_core::sound::RATE;
use pc_core::spectrum::{self, Analyser};
use pc_media::engine::Engine;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

/// Steps of pitch for each side.
const BANDS: usize = 60;
/// Samples that tell low notes apart, and the notes looked at, C2 to B8.
const LONG: usize = 32768;
const FIRST: i32 = 36;
const NOTES: usize = 84;
/// Seconds between two looks at the chord.
const CHORD: f32 = 0.25;
/// Seconds that count for level and correlation, and between two new numbers.
const TOGETHER: f32 = 0.3;
const READ: f32 = 0.5;
/// Points of the hologram.
const POINTS: usize = 3400;
/// Particles, places of their trail, seconds between two of them.
const GRAINS: usize = 1500;
const TRAIL: usize = 10;
const TRAIL_STEP: f32 = 0.08;
/// Rings of the tunnel, their distance, points of each.
const RINGS: usize = 32;
const APART: f32 = 0.42;
const ROUND: usize = 160;

const VIOLET: Color32 = Color32::from_rgb(138, 125, 255);
const WARM: Color32 = Color32::from_rgb(245, 178, 76);
const DIM: Color32 = Color32::from_rgb(46, 80, 90);

/// Low notes violet, middle ones green, high ones nearly white.
fn tone(u: f32) -> Color32 {
    if u < 0.5 {
        VIOLET.lerp_to_gamma(stage::accent(), u.max(0.0) * 2.0)
    } else {
        stage::accent().lerp_to_gamma(LIGHT, (u * 2.0 - 1.0).min(1.0))
    }
}

/// Light is added to what is behind it.
fn light(c: Color32, much: f32) -> Color32 {
    c.gamma_multiply(much.clamp(0.0, 1.0)).additive()
}

/// Place from 0 to 1 of a frequency.
fn place_of(hz: f32) -> f32 {
    (hz / PITCH.0).ln() / (PITCH.1 / PITCH.0).ln()
}

/// Value between the steps, `u` from 0 to 1.
fn at(v: &[f32], u: f32) -> f32 {
    let x = u.clamp(0.0, 1.0) * (v.len() - 1) as f32;
    let i = (x as usize).min(v.len() - 2);
    egui::lerp(v[i]..=v[i + 1], x - i as f32)
}

/// Every step spreads to those beside it, about `wide` steps far.
fn soften(v: &[f32], wide: f32) -> Vec<f32> {
    let spread = (wide * 2.0).ceil() as i32;
    let last = v.len() as i32 - 1;
    (0..=last)
        .map(|i| {
            let (mut sum, mut all) = (0.0, 0.0);
            for d in -spread..=spread {
                let share = (-(d as f32 / wide).powi(2)).exp();
                sum += share * v[(i + d).clamp(0, last) as usize];
                all += share;
            }
            sum / all
        })
        .collect()
}

/// A line with soft edges and a colour for every point, `wide` from the middle to
/// the edge.
fn ribbon(m: &mut epaint::Mesh, points: &[(Pos2, Color32)], wide: f32) {
    let base = m.vertices.len() as u32;
    let last = points.len().saturating_sub(1);
    for (i, (q, c)) in points.iter().enumerate() {
        let along = points[(i + 1).min(last)].0 - points[i.saturating_sub(1)].0;
        let across = along.normalized().rot90() * wide;
        m.colored_vertex(*q - across, Color32::TRANSPARENT);
        m.colored_vertex(*q, *c);
        m.colored_vertex(*q + across, Color32::TRANSPARENT);
    }
    for i in 0..last as u32 {
        for k in [base + i * 3, base + i * 3 + 1] {
            m.add_triangle(k, k + 1, k + 3);
            m.add_triangle(k + 1, k + 3, k + 4);
        }
    }
}

/// A round light that gets weaker towards its edge.
fn glow(m: &mut epaint::Mesh, q: Pos2, far: f32, c: Color32, much: f32) {
    const N: u32 = 28;
    let base = m.vertices.len() as u32;
    m.colored_vertex(q, light(c, much));
    for (part, seen) in [(0.4, 0.34), (1.0, 0.0)] {
        for i in 0..N {
            let d = Vec2::angled(TAU * i as f32 / N as f32);
            m.colored_vertex(q + d * far * part, light(c, much * seen));
        }
    }
    for i in 0..N {
        let (a, b) = (base + 1 + i, base + 1 + (i + 1) % N);
        m.add_triangle(base, a, b);
        m.add_triangle(a, b, a + N);
        m.add_triangle(b, a + N, b + N);
    }
}

fn label(p: &egui::Painter, q: Pos2, text: &str, size: f32, c: Color32) {
    // whole sizes only, every other one costs a new set of letters
    let font = FontId::proportional(size.round().max(11.0));
    p.text(q, Align2::CENTER_CENTER, text, font, c);
}

/// A flat picture that can be tipped in space. Untouched it is seen from the front.
struct Plate {
    middle: Pos2,
    size: f32,
    yaw: (f32, f32),
    pitch: (f32, f32),
}

impl Plate {
    fn new(middle: Pos2, size: f32, turn: Vec2) -> Plate {
        Plate {
            middle,
            size,
            yaw: (-turn.x).sin_cos(),
            pitch: turn.y.sin_cos(),
        }
    }

    /// x right and y down, 1 is the size of the picture.
    fn at(&self, v: Vec2) -> Pos2 {
        let ((ys, yc), (ps, pc)) = (self.yaw, self.pitch);
        let (x, z) = (v.x * yc, -v.x * ys);
        let (y, near) = (v.y * pc + z * ps, z * pc - v.y * ps);
        self.middle + Vec2::new(x, y) * (self.size * 5.0 / (5.0 - near))
    }

    /// `turn` clockwise from the top.
    fn round(&self, turn: f32, far: f32) -> Pos2 {
        self.at(Vec2::new(turn.sin(), -turn.cos()) * far)
    }

    fn arc(&self, p: &egui::Painter, far: f32, (from, to): (f32, f32), s: Stroke) {
        let n = ((to - from).abs() * 24.0).ceil().max(2.0) as usize;
        let way = (0..=n).map(|i| egui::lerp(from..=to, i as f32 / n as f32));
        p.add(Shape::line(way.map(|a| self.round(a, far)).collect(), s));
    }
}

#[derive(Clone)]
struct Grain {
    at: Vec2,
    age: f32,
    /// The newest place first.
    trail: [Vec2; TRAIL],
}

struct Ring {
    number: i64,
    left: Vec<f32>,
    right: Vec<f32>,
    beat: f32,
}

pub struct Future {
    long: Analyser,
    fresh: bool,
    /// Runs only while music plays; `run` from 0 to 1 lets it start and stop softly.
    time: f32,
    run: f32,
    left: Vec<f32>,
    right: Vec<f32>,
    /// How loud left and right are, 0 to 1.
    sides: [f32; 2],
    /// Rises with every beat of the bass, and its usual level.
    beat: f32,
    bass: f32,
    db: f32,
    correlation: Option<f32>,
    notes: [f32; 12],
    wanted: [f32; 12],
    chords: Chords,
    looked: f32,
    read: f32,
    rings: VecDeque<Ring>,
    way: f32,
    grains: Vec<Grain>,
    step: f32,
    flow: f32,
    seed: u32,
}

impl Default for Future {
    fn default() -> Future {
        Future {
            long: Analyser::new(LONG),
            fresh: true,
            time: 0.0,
            run: 0.0,
            left: vec![0.0; BANDS],
            right: vec![0.0; BANDS],
            sides: [0.0; 2],
            beat: 0.0,
            bass: 0.0,
            db: -120.0,
            correlation: None,
            notes: [0.0; 12],
            wanted: [0.0; 12],
            chords: Chords::default(),
            looked: 0.0,
            read: 0.0,
            rings: VecDeque::new(),
            way: 0.0,
            grains: Vec::new(),
            step: 0.0,
            flow: 0.0,
            seed: 1,
        }
    }
}

impl Future {
    /// Draws a look into `r`, which zoom has changed already; `place` is all that can
    /// be seen of it. True while it moves.
    pub fn show(
        &mut self,
        p: &egui::Painter,
        (r, place): (Rect, Rect),
        look: Look,
        engine: Option<&Engine>,
        (turn, dt): (Vec2, f32),
    ) -> bool {
        let playing = engine.is_some_and(|e| e.is_playing());
        let goal = if playing { 1.0 } else { 0.0 };
        self.run += (goal - self.run) * ease(dt, 0.3);
        if !playing && self.run < 0.02 {
            self.run = 0.0;
        }
        let dt = dt * self.run;
        self.time += dt;
        if playing || self.fresh {
            if let Some(e) = engine {
                self.listen(e, look, if self.fresh { 10.0 } else { dt });
            }
        }
        self.fresh = false;
        match look {
            Look::Hologram => self.hologram(p, r, turn),
            Look::Rings => self.cockpit(p, r, turn),
            Look::Plasma => self.plasma(p, r, turn),
            Look::Stream => self.stream(p, (r, place), dt),
            Look::Tunnel => self.tunnel(p, (r, place), turn, dt),
            _ => self.harmony(p, r, turn),
        }
        self.run > 0.0
    }

    /// The values in words, for tests.
    #[cfg(feature = "uitest")]
    pub fn told(&self) -> String {
        let c = self.correlation.map_or("-".into(), |c| format!("{c:.2}"));
        let chord = self.chords.name.as_deref().unwrap_or("-");
        let sum: f32 = self.left.iter().chain(&self.right).sum();
        let (t, db) = (self.time, self.db);
        format!("t {t:.2} db {db:.1} corr {c} chord {chord} sum {sum:.3}")
    }

    fn listen(&mut self, e: &Engine, look: Look, dt: f32) {
        let (_, _, s) = e.history((TOGETHER * RATE) as usize);
        if s.is_empty() {
            return;
        }
        let up = ease(dt, 0.1);
        let follow = |old: &mut f32, new: f32, fall: f32| {
            *old = if new > *old {
                *old + (new - *old) * up
            } else {
                new.max(*old - fall * dt)
            };
        };
        let new_part = &s[s.len().saturating_sub(spectrum::SIZE)..];
        for (c, old) in [&mut self.left, &mut self.right].into_iter().enumerate() {
            let one: Vec<f32> = new_part.iter().map(|v| v[c]).collect();
            let new = spectrum::levels(&one, BANDS, PITCH.0, PITCH.1);
            for (o, n) in old.iter_mut().zip(new) {
                follow(o, n, 0.65);
            }
        }
        let db = signal::rms_db(&s);
        for (o, db) in self.sides.iter_mut().zip(db) {
            follow(o, (1.0 + db / 42.0).clamp(0.0, 1.0), 0.5);
        }
        // the two lowest octaves against what they usually have
        let low = self.left[..12].iter().chain(&self.right[..12]);
        let low = low.fold(0.0f32, |a, b| a.max(*b));
        self.bass += (low - self.bass) * ease(dt, 0.6);
        follow(
            &mut self.beat,
            ((low - self.bass) * 4.0).clamp(0.0, 1.0),
            1.4,
        );

        self.read -= dt;
        if self.read <= 0.0 {
            self.read = READ;
            let power = db.map(|v| 10f32.powf(v / 10.0));
            self.db = spectrum::power_db((power[0] + power[1]) / 2.0);
            self.correlation = signal::correlation(&s);
        }
        if look != Look::Harmony {
            return;
        }
        self.looked -= dt;
        if self.looked <= 0.0 {
            self.looked = CHORD;
            let (_, _, s) = e.history(LONG);
            let power: Vec<f32> = self
                .long
                .both(&s)
                .iter()
                .map(|v| (v[0] + v[1]) / 2.0)
                .collect();
            self.wanted = harmony::notes(&spectrum::tones(&power, FIRST, NOTES), FIRST);
            if dt > 1.0 {
                self.notes = self.wanted;
            }
            self.chords.hear(&self.wanted, CHORD);
        }
        let calm = ease(dt, 0.4);
        for (o, n) in self.notes.iter_mut().zip(self.wanted) {
            *o += (n - *o) * calm;
        }
    }

    fn level(&self) -> f32 {
        (self.sides[0] + self.sides[1]) / 2.0
    }

    fn both(&self, u: f32) -> f32 {
        (at(&self.left, u) + at(&self.right, u)) / 2.0
    }

    /// A ball of points: low notes bulge it below, high ones above, left and right
    /// where they are.
    fn hologram(&self, p: &egui::Painter, r: Rect, turn: Vec2) {
        let size = r.width().min(r.height()) * 0.28;
        let c = r.center() - Vec2::new(0.0, r.height() * 0.05);
        let foot = r.bottom() - r.height() * 0.05;
        let mut m = epaint::Mesh::default();
        let beam = 0.13 + 0.1 * self.level();
        for (x, y, much) in [
            (-0.28, foot, beam),
            (0.28, foot, beam),
            (-1.35, c.y, 0.0),
            (1.35, c.y, 0.0),
        ] {
            m.colored_vertex(Pos2::new(c.x + x * size, y), light(stage::accent(), much));
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 2, 3);
        for i in 0..3 {
            let wide = size * (0.28 + 0.2 * i as f32 + 0.06 * self.beat);
            p.add(Shape::ellipse_stroke(
                Pos2::new(c.x, foot),
                Vec2::new(wide, wide * 0.2),
                Stroke::new(1.0_f32, light(stage::accent(), 0.5 - 0.13 * i as f32)),
            ));
        }
        let (left, right) = (soften(&self.left, 2.0), soften(&self.right, 2.0));
        let (ss, sc) = (self.time * 0.16).sin_cos();
        let (ys, yc) = (-turn.x).sin_cos();
        let (ps, pc) = (0.33 + turn.y).sin_cos();
        let scan = (self.time * 0.5).sin() * 1.1;
        let dot = (size / 105.0).max(1.0);
        for i in 0..POINTS {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / POINTS as f32;
            let (a, b) = ((i as f32 * 2.399_963) % TAU).sin_cos();
            let ring = (1.0 - y * y).sqrt();
            // it spins, but left stays left
            let (x, z) = (ring * (a * sc + b * ss), ring * (b * sc - a * ss));
            let u = (1.0 + y) / 2.0;
            let side = (0.5 + x * 0.8).clamp(0.0, 1.0);
            let v = egui::lerp(at(&left, u)..=at(&right, u), side);
            let k = 1.0 + 0.75 * v.powf(1.5) + 0.05 * self.level();
            let (x, y, z) = (x * k, y * k, z * k);
            let (x, z) = (x * yc + z * ys, z * yc - x * ys);
            let (h, near) = (y * pc - z * ps, y * ps + z * pc);
            let q = c + Vec2::new(x, -h) * (size * 3.6 / (3.6 - near));
            let near = ((near + 1.3) / 2.6).clamp(0.0, 1.0);
            let line = (-(y - scan).powi(2) * 90.0).exp();
            let much = 0.12 + 0.45 * near + 0.45 * v * near + 0.4 * line;
            let col = tone(u).lerp_to_gamma(LIGHT, (v * 0.5 + line * 0.7).min(1.0));
            // six corners that fade away look like a round dot
            let far = dot * (1.1 + 1.1 * near + 1.2 * v);
            let base = m.vertices.len() as u32;
            m.colored_vertex(q, light(col, much * 1.3));
            for k in 0..6 {
                let d = Vec2::angled(TAU * k as f32 / 6.0);
                m.colored_vertex(q + d * far, Color32::TRANSPARENT);
            }
            for k in 0..6 {
                m.add_triangle(base, base + 1 + k, base + 1 + (k + 1) % 6);
            }
        }
        p.add(m);
    }

    /// Rings with level, correlation, beat and the spectrum of both sides.
    fn cockpit(&self, p: &egui::Painter, r: Rect, turn: Vec2) {
        let size = (r.height() * 0.47).min(r.width() * 0.43);
        let plate = Plate::new(r.center(), size, turn);
        let line = |wide: f32, c: Color32, much: f32| Stroke::new(wide, light(c, much));
        let whole = (0.0, TAU);
        for i in 0..180 {
            let a = TAU * i as f32 / 180.0;
            let (long, c) = if i % 15 == 0 {
                (0.04, stage::accent())
            } else {
                (0.018, stage::muted().gamma_multiply(0.4))
            };
            let ends = [plate.round(a, 1.0), plate.round(a, 1.0 - long)];
            p.line_segment(ends, line(1.0, c, 0.85));
        }
        for i in 0..3 {
            let a = self.time * 0.12 + TAU * i as f32 / 3.0;
            plate.arc(p, 1.04, (a, a + 0.7), line(2.0, stage::accent(), 0.7));
        }
        for i in 0..4 {
            let a = TAU * i as f32 / 4.0 - self.time * 0.18;
            plate.arc(p, 0.42, (a, a + 0.9), line(2.0, VIOLET, 0.6));
        }
        plate.arc(p, 0.62, whole, line(1.0, DIM, 1.0));
        plate.arc(p, 0.9, whole, line(1.0, DIM, 0.6));
        // low notes above, high ones below, each side its own half
        let turn_of = |u: f32| 0.06 + u * (PI - 0.12);
        let mut m = epaint::Mesh::default();
        for (levels, side) in [(&self.right, 1.0), (&self.left, -1.0)] {
            let levels = soften(levels, 1.2);
            let points: Vec<(Pos2, Color32)> = (0..=160)
                .map(|i| {
                    let u = i as f32 / 160.0;
                    let q = plate.round(side * turn_of(u), 0.62 + 0.28 * at(&levels, u));
                    (q, tone(u))
                })
                .collect();
            for (wide, much) in [(6.0, 0.2), (1.7, 1.0)] {
                let part: Vec<_> = points.iter().map(|(q, c)| (*q, light(*c, much))).collect();
                ribbon(&mut m, &part, wide);
            }
        }
        p.add(m);
        let small = (size * 0.07).clamp(11.0, 22.0);
        for (hz, name) in [(50.0, "50"), (200.0, "200"), (1e3, "1k"), (5e3, "5k")] {
            for side in [-1.0, 1.0] {
                let q = plate.round(side * turn_of(place_of(hz)), 0.545);
                label(p, q, name, small, stage::muted());
            }
        }
        for (x, name) in [(-1.12, "L"), (1.12, "R")] {
            let q = plate.at(Vec2::new(x, 0.0));
            label(p, q, name, small * 1.3, stage::text());
        }
        // the level from -36 to 0 dB
        let v = (1.0 + self.db / 36.0).clamp(0.0, 1.0);
        plate.arc(p, 0.34, (-2.2, 2.2), line(5.0, DIM, 1.0));
        if v > 0.0 {
            let c = if v > 0.92 { WARM } else { stage::accent() };
            plate.arc(p, 0.34, (-2.2, -2.2 + 4.4 * v), line(5.0, c, 0.95));
        }
        let pulse = line(1.5, LIGHT, 0.12 + 0.6 * self.beat);
        plate.arc(p, 0.27 + 0.03 * self.beat, whole, pulse);
        let number = |v: f32, digits: usize| {
            let sign = if v < 0.0 { "\u{2212}" } else { "" };
            format!("{sign}{:.digits$}", v.abs())
        };
        let (db, unit) = if self.db < -100.0 {
            ("\u{2013}".into(), "silent")
        } else {
            (number(self.db, 1), "dBFS")
        };
        let down = |y: f32| plate.at(Vec2::new(0.0, y));
        label(p, down(-0.03), &db, size * 0.15, stage::text());
        label(p, down(0.1), unit, small * 0.9, stage::muted());
        let c = self.correlation.map_or("\u{2013}".into(), |c| number(c, 2));
        let c = format!("corr. {c}");
        label(p, down(0.5), &c, small * 0.95, stage::muted());
    }

    /// Field lines from the left to the right channel, each swings with its pitch.
    fn plasma(&self, p: &egui::Painter, r: Rect, turn: Vec2) {
        const LINES: usize = 23;
        const STEPS: usize = 64;
        let size = (r.width() * 0.36).min(r.height() * 0.62);
        let plate = Plate::new(r.center(), size, turn);
        // the outermost line just fits into the place
        let most = 2.0 * (r.height() * 0.37 / size).atan();
        let mut m = epaint::Mesh::default();
        for j in 0..LINES {
            let u = 1.0 - j as f32 / (LINES - 1) as f32;
            let bend = (u - 0.5) * 2.0 * most;
            let v = self.both(u);
            let points: Vec<Pos2> = (0..=STEPS)
                .map(|i| {
                    let k = i as f32 / STEPS as f32;
                    let a = bend * (2.0 * k - 1.0);
                    let at = if bend.abs() < 0.02 {
                        Vec2::new(k * 2.0 - 1.0, 0.0)
                    } else {
                        Vec2::new(a.sin(), a.cos() - bend.cos()) / bend.sin()
                    };
                    // swings in place and stands still at the poles
                    let hull = (k * PI).sin().powi(2) * v * 0.24;
                    let wave = (k * 7.0 + j as f32 * 1.3).sin();
                    let swing = (self.time * 1.9 + j as f32 * 0.8).sin();
                    let y = at.y * (1.0 + 0.2 * self.level()) + hull * wave * swing;
                    plate.at(Vec2::new(at.x, -y))
                })
                .collect();
            let c = tone(u).lerp_to_gamma(LIGHT, v * 0.35);
            for (wide, much) in [(7.0, 0.05 + 0.16 * v), (1.5, 0.28 + 0.72 * v)] {
                let part: Vec<_> = points.iter().map(|q| (*q, light(c, much))).collect();
                ribbon(&mut m, &part, wide);
            }
            let k = (self.time * (0.09 + 0.012 * (j % 5) as f32) + j as f32 * 0.37).fract();
            let x = k * STEPS as f32;
            let i = (x as usize).min(STEPS - 1);
            let q = points[i] + (points[i + 1] - points[i]) * x.fract();
            let much = (k * PI).sin() * (0.3 + 0.7 * v);
            glow(&mut m, q, size * (0.025 + 0.035 * v), LIGHT, much);
        }
        for (x, v, c) in [
            (-1.0, self.sides[0], VIOLET),
            (1.0, self.sides[1], stage::accent()),
        ] {
            let q = plate.at(Vec2::new(x, 0.0));
            glow(&mut m, q, size * (0.25 + 0.4 * v), c, 0.6);
            glow(&mut m, q, size * (0.07 + 0.09 * v), LIGHT, 1.0);
        }
        p.add(m);
        for (x, name) in [(-1.24, "L"), (1.24, "R")] {
            let q = plate.at(Vec2::new(x, 0.0));
            label(p, q, name, (size * 0.08).clamp(12.0, 26.0), stage::text());
        }
    }

    fn random(&mut self) -> f32 {
        // xorshift
        let s = &mut self.seed;
        *s ^= *s << 13;
        *s ^= *s >> 17;
        *s ^= *s << 5;
        (*s >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Moves the particles on.
    fn drift(&mut self, wide: f32, dt: f32) {
        let level = self.level();
        self.flow += dt * (0.03 + 0.1 * level);
        self.step += dt;
        let mark = self.step >= TRAIL_STEP;
        if mark {
            self.step %= TRAIL_STEP;
        }
        let (flow, speed) = (self.flow, dt * (0.018 + 0.11 * level));
        let mut grains = std::mem::take(&mut self.grains);
        for g in &mut grains {
            let (x, y) = (g.at.x * wide * 3.2, g.at.y * 3.2);
            // the current has no sources, so the particles stay spread evenly
            let across = 1.0
                + 1.1 * (y * 2.0 + (x * 1.1 + flow).sin() * 1.4).cos()
                + 0.5 * (y * 3.7 - x + flow * 2.0).sin();
            let down =
                1.05 * (x * 1.7 + flow * 1.3).sin() * (y * 0.9).cos() + 0.45 * (x * 3.1 + y).cos();
            g.at += Vec2::new(across / wide, down) * speed;
            g.age += dt * 0.12;
            let near = -0.02..=1.02;
            if g.age > 1.0 || !near.contains(&g.at.x) || !near.contains(&g.at.y) {
                g.at = Vec2::new(self.random(), self.random());
                g.trail = [g.at; TRAIL];
                g.age = 0.0;
            } else if mark {
                g.trail.rotate_right(1);
                g.trail[0] = g.at;
            }
        }
        self.grains = grains;
    }

    /// Particles in a whirling current: the level drives them, the pitch at their
    /// height lights them.
    fn stream(&mut self, p: &egui::Painter, (r, place): (Rect, Rect), dt: f32) {
        let wide = r.width() / r.height();
        if self.grains.is_empty() {
            for _ in 0..GRAINS {
                let at = Vec2::new(self.random(), self.random());
                let age = self.random();
                let trail = [at; TRAIL];
                self.grains.push(Grain { at, age, trail });
            }
            // the first picture has its trails already
            for _ in 0..30 {
                self.drift(wide, 0.05);
            }
        }
        self.drift(wide, dt);
        let (left, right) = (soften(&self.left, 1.2), soften(&self.right, 1.2));
        let mut m = epaint::Mesh::default();
        for g in &self.grains {
            let u = 1.0 - g.at.y;
            let v = (at(&left, u) + at(&right, u)) / 2.0;
            let c = tone(u).lerp_to_gamma(LIGHT, v * 0.4);
            let much = (g.age * PI).sin() * (0.35 + 0.95 * v);
            let points: Vec<(Pos2, Color32)> = std::iter::once(&g.at)
                .chain(&g.trail)
                .enumerate()
                .map(|(i, at)| {
                    let q = r.min + *at * r.size();
                    let left = 1.0 - i as f32 / TRAIL as f32;
                    (q, light(c, much * left * border(place, q)))
                })
                .collect();
            ribbon(&mut m, &points, 1.3 + 1.2 * v);
        }
        p.add(m);
    }

    /// A flight through rings, each the spectrum of one moment.
    fn tunnel(&mut self, p: &egui::Painter, (r, place): (Rect, Rect), turn: Vec2, dt: f32) {
        self.way += dt * (1.2 + 0.6 * self.level());
        let newest = (self.way / APART) as i64;
        let mut next = self
            .rings
            .front()
            .map_or(newest - RINGS as i64 + 1, |r| r.number + 1);
        if next <= newest {
            let (left, right) = (soften(&self.left, 2.5), soften(&self.right, 2.5));
            while next <= newest {
                self.rings.push_front(Ring {
                    number: next,
                    left: left.clone(),
                    right: right.clone(),
                    beat: self.beat,
                });
                next += 1;
            }
            self.rings.truncate(RINGS);
        }
        const FAR: f32 = RINGS as f32 * APART;
        // pulling looks into another direction
        let yaw = (turn.x + PI).rem_euclid(TAU) - PI;
        let middle = |z: f32| {
            let t = self.time;
            Vec2::new(
                (z * 0.21 + t * 0.13).sin() * 0.09 + yaw * 0.3,
                (z * 0.17 + t * 0.1).sin() * 0.055 + turn.y * 0.3,
            ) * z
        };
        let scale = r.width().max(r.height()) * 0.5;
        let mut m = epaint::Mesh::default();
        let mut before: Option<Vec<(Pos2, Color32)>> = None;
        // from the far end to the near one
        for ring in &self.rings {
            let z = FAR - (self.way - ring.number as f32 * APART);
            if z < 0.45 {
                continue;
            }
            let seen = ((FAR - z) / 3.0).min(1.0) * ((z - 0.45) / 0.9).min(1.0);
            let c = middle(z);
            let mut threads = Vec::with_capacity(ROUND / 8);
            let points: Vec<(Pos2, Color32)> = (0..=ROUND)
                .map(|i| {
                    // low notes below, high ones above
                    let (s, k) = (TAU * i as f32 / ROUND as f32).sin_cos();
                    let u = (1.0 - k) / 2.0;
                    let (l, r2) = (at(&ring.left, u), at(&ring.right, u));
                    // both sides meet above and below
                    let v = egui::lerp(l..=r2, (0.5 + s * 1.5).clamp(0.0, 1.0));
                    let far = 1.2 - 0.7 * v.powf(1.5);
                    let q = r.center() + (c + Vec2::new(s, k) * far) * (scale / z);
                    let edge = border(place, q);
                    if i % 8 == 0 && i < ROUND {
                        threads.push((q, light(DIM, 0.6 * seen * edge)));
                    }
                    let c = tone(u).lerp_to_gamma(LIGHT, 0.25 * v + 0.3 * ring.beat);
                    (q, light(c, seen * edge * (0.2 + 0.8 * v)))
                })
                .collect();
            ribbon(&mut m, &points, (1.0 + 1.3 / z).min(3.5));
            if let Some(old) = before.replace(threads) {
                for (a, b) in old.iter().zip(before.iter().flatten()) {
                    ribbon(&mut m, &[*a, *b], 1.0);
                }
            }
        }
        p.add(m);
    }

    /// Notes that sound together are tied. They stand in the circle of fifths, so
    /// related ones are neighbours.
    fn harmony(&self, p: &egui::Painter, r: Rect, turn: Vec2) {
        let size = r.width().min(r.height()) * 0.42;
        let lean = (self.time * 0.1).sin() * 0.05;
        let plate = Plate::new(r.center(), size, turn);
        let mut m = epaint::Mesh::default();
        for i in 0..130 {
            let k = i as f32;
            let at = Vec2::new((k * 0.61803).fract(), (k * 0.41421 + 0.13).fract());
            let much = 0.3 + (k * 0.7321).fract() * 0.7;
            let much = much * (0.7 + 0.3 * (self.time * 0.6 + at.x * 40.0).sin());
            glow(
                &mut m,
                r.min + at * r.size(),
                2.4,
                stage::accent(),
                0.4 * much,
            );
        }
        let place = |i: usize| {
            let a = TAU * (i * 7 % 12) as f32 / 12.0 + lean;
            Vec2::new(a.sin(), -a.cos())
        };
        plate.arc(p, 1.0, (0.0, TAU), Stroke::new(1.0_f32, light(DIM, 1.0)));
        for i in 0..12 {
            for j in i + 1..12 {
                let v = ((self.notes[i].min(self.notes[j]) - 0.35) / 0.5).clamp(0.0, 1.0);
                if v <= 0.0 {
                    continue;
                }
                let (a, b) = (place(i), place(j));
                // notes opposite each other pass by the name in the middle
                let mid = (a + b) * 0.31;
                let aside = 0.9 * (1.0 - mid.length() / 0.2).max(0.0);
                let mid = mid + (b - a).normalized().rot90() * aside;
                let way = |t: f32| {
                    let o = 1.0 - t;
                    plate.at(a * (o * o) + mid * (2.0 * o * t) + b * (t * t))
                };
                let c = VIOLET.lerp_to_gamma(stage::accent(), v);
                for (wide, much) in [(8.0, 0.2), (1.7, 1.0)] {
                    let points = (0..=28).map(|k| (way(k as f32 / 28.0), light(c, much * v)));
                    ribbon(&mut m, &points.collect::<Vec<_>>(), wide);
                }
                let t = (self.time * 0.22 + i as f32 * 0.31 + j as f32 * 0.17).fract();
                glow(&mut m, way(t), 8.0, LIGHT, v * (t * PI).sin());
            }
        }
        for (i, v) in self.notes.iter().enumerate() {
            let v = v.clamp(0.0, 1.0);
            let q = plate.at(place(i));
            glow(
                &mut m,
                q,
                size * (0.05 + 0.17 * v),
                stage::accent(),
                0.25 + 0.6 * v,
            );
        }
        p.add(m);
        let small = (size * 0.09).clamp(12.0, 26.0);
        for (i, name) in harmony::NAMES.iter().enumerate() {
            let v = self.notes[i].clamp(0.0, 1.0);
            let c = stage::accent().lerp_to_gamma(LIGHT, v);
            let q = plate.at(place(i));
            p.circle_filled(q, size * (0.014 + 0.025 * v), light(c, 0.45 + 0.55 * v));
            let c = stage::muted().lerp_to_gamma(LIGHT, v);
            label(p, plate.at(place(i) * (1.14 + 0.04 * v)), name, small, c);
        }
        let chord = self.chords.name.as_deref().unwrap_or("\u{2013}");
        label(
            p,
            plate.at(Vec2::new(0.0, -0.03)),
            chord,
            size * 0.27,
            LIGHT,
        );
        word(
            p,
            plate.at(Vec2::new(0.0, 0.17)),
            Align2::CENTER_CENTER,
            "Chord",
        );
    }
}

/// Light fades towards the edges of its place, so nothing looks cut off.
fn border(place: Rect, q: Pos2) -> f32 {
    let x = (q.x - place.left()).min(place.right() - q.x);
    let y = (q.y - place.top()).min(place.bottom() - q.y);
    (x.min(y) / (place.height() * 0.13)).clamp(0.0, 1.0)
}
