//! Measurements of the music in 3D, with axes and units. They move calmly, so
//! they can be watched, and stand still while the music is paused.
//! What each value means is written down in docs/analysis.md.

use crate::theme::{self, stage};
use crate::visual::{thread, word, Knot, LIGHT};
use eframe::egui::{self, epaint, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use pc_core::colours::Colours;
use pc_core::config::Look;
use pc_core::signal;
use pc_core::sound::RATE;
use pc_core::spectrum::{self, Analyser, Tone};
use pc_media::engine::Engine;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// The waterfall: samples between two rows (64 ms), rows, columns and range in Hz.
const HOP: u64 = 3072;
const DEEP: usize = 65;
const WIDE: usize = 120;
const HEARING: (f32, f32) = (20.0, 20e3);
/// The stereo field: steps of pitch and side, range in Hz.
const ROWS: usize = 60;
const SIDES: usize = 41;
const FIELD: (f32, f32) = (40.0, 16e3);
/// The helix: MIDI notes from C2 to B8.
const FIRST: i32 = 36;
const NOTES: usize = 84;
/// Samples that tell low notes apart, and faster ones for high notes.
const LONG: usize = 32768;
const SHORT: usize = 8192;
/// Lowest level that is drawn, in dB.
const FLOOR: f32 = -80.0;
/// Seconds shown of the wave.
const PHASE: f32 = 0.04;
const WAVE: f32 = 0.025;
const TRACE: f32 = 0.06;
/// Seconds that count for correlation and level.
const TOGETHER: f32 = 0.3;

/// The wave is far too fast for the eye. So a piece of it is held for `HOLD` samples of
/// listening, its picture glides on `SLOW` times slower than the sound, and the next
/// piece fades in during `FADE` samples.
const BLOCK: usize = 16384;
const HOLD: u64 = 120_000;
const FADE: u64 = 38_400;
const SLOW: u64 = 125;
/// Highest sound of these curves in Hz; above it they would only be a tangle.
const CALM: f32 = 500.0;
/// Left out at the end of a piece, where the cut disturbs the result.
const REST: usize = 1024;
/// One of so many samples is a point of the curves.
const STEP: usize = 4;
/// How the levels of notes and summits follow the sound: seconds to rise, dB per
/// second to fall.
const RISE: f32 = 0.12;
const FALL: f32 = 30.0;
/// Samples between two changes of the numbers beside the name.
const READ: u64 = 24_000;

/// Looks at a box around the origin: x right, y up, z towards the viewer.
struct Eye {
    yaw: (f32, f32),
    pitch: (f32, f32),
    half: [f32; 3],
    k: f32,
    shift: Vec2,
    /// Middle of the box on the screen.
    middle: Pos2,
}

impl Eye {
    fn new(r: Rect, half: [f32; 3], yaw: f32, pitch: f32) -> Eye {
        let mut eye = Eye {
            yaw: yaw.sin_cos(),
            pitch: pitch.clamp(0.0, 1.5).sin_cos(),
            half,
            k: 1.0,
            shift: Vec2::ZERO,
            middle: r.center(),
        };
        // the whole box fits into the place, with room for the words
        let mut space = Rect::NOTHING;
        for i in 0..8 {
            let end = |a: usize| if i >> a & 1 == 0 { -half[a] } else { half[a] };
            space.extend_with(eye.see([end(0), end(1), end(2)]).0);
        }
        let room = r.shrink2(Vec2::new(44.0, 20.0));
        let k = (room.width() / space.width()).min(room.height() / space.height());
        eye.shift = room.center().to_vec2() - space.center().to_vec2() * k;
        eye.k = k;
        eye.middle = eye.see([0.0; 3]).0;
        eye
    }

    /// The point on the screen and how near it is.
    fn see(&self, [x, y, z]: [f32; 3]) -> (Pos2, f32) {
        let ((ys, yc), (ps, pc)) = (self.yaw, self.pitch);
        let (x, z) = (x * yc + z * ys, z * yc - x * ys);
        let (y, near) = (y * pc - z * ps, y * ps + z * pc);
        let k = 9.0 / (9.0 - near) * self.k;
        (Pos2::new(x * k, -y * k) + self.shift, near)
    }

    fn at(&self, v: [f32; 3]) -> Pos2 {
        self.see(v).0
    }

    /// The ends of x and z that lie nearer to the viewer.
    fn near(&self) -> (f32, f32) {
        let side = |v: f32, half: f32| if v >= 0.0 { half } else { -half };
        (
            side(-self.yaw.0, self.half[0]),
            side(self.yaw.1, self.half[2]),
        )
    }

    /// A word outside of the box beside a point of its edge. One that would cover
    /// another is left out, or moved outwards if it `must` be there.
    fn name(
        &self,
        p: &egui::Painter,
        (v, far): ([f32; 3], f32),
        text: &str,
        must: bool,
        taken: &mut Vec<Rect>,
    ) {
        let q = self.at(v);
        let away = (q - self.middle).normalized();
        let g = p.layout_no_wrap(text.into(), FontId::proportional(12.0), stage::muted());
        for i in 0..if must { 6 } else { 1 } {
            let at = Rect::from_center_size(q + away * (far + i as f32 * 8.0), g.size());
            if !taken
                .iter()
                .any(|t| t.intersects(at.expand2(Vec2::new(3.0, -2.0))))
            {
                p.galley(at.min, g, stage::muted());
                taken.push(at);
                return;
            }
        }
    }

    /// Floor, the two walls behind and the marks of the axes, each mark with its place
    /// from -1 to 1. The marks lie on the edges in front, from wherever one looks.
    fn axes(&self, p: &egui::Painter, marks: [&[(f32, &str)]; 3], names: [&str; 3]) {
        let [x, y, z] = self.half;
        let (nx, nz) = self.near();
        let thin = Stroke::new(1.0_f32, stage::muted().gamma_multiply(0.3));
        let line = |a: [f32; 3], b: [f32; 3]| p.line_segment([self.at(a), self.at(b)], thin);
        for (m, _) in marks[0] {
            line([m * x, -y, -z], [m * x, -y, z]);
            line([m * x, -y, -nz], [m * x, y, -nz]);
        }
        for (m, _) in marks[2] {
            line([-x, -y, m * z], [x, -y, m * z]);
            line([-nx, -y, m * z], [-nx, y, m * z]);
        }
        for (m, _) in marks[1] {
            line([-x, m * y, -nz], [x, m * y, -nz]);
            line([-nx, m * y, -z], [-nx, m * y, z]);
        }
        for (a, b) in [
            ([-x, -y, -z], [x, -y, -z]),
            ([-x, -y, z], [x, -y, z]),
            ([-x, -y, -z], [-x, -y, z]),
            ([x, -y, -z], [x, -y, z]),
        ] {
            line(a, b);
        }
        let mut taken = Vec::new();
        // upwards at the edge that is furthest to the left
        let corner = [(-x, -z), (-x, z), (x, -z), (x, z)]
            .into_iter()
            .min_by(|a, b| {
                let left = |c: &(f32, f32)| self.at([c.0, 0.0, c.1]).x;
                left(a).total_cmp(&left(b))
            })
            .unwrap_or((-x, -z));
        for (m, text) in marks[1] {
            let q = self.at([corner.0, m * y, corner.1]);
            taken.push(word(p, q - Vec2::new(6.0, 0.0), Align2::RIGHT_CENTER, text));
        }
        for (m, text) in marks[0] {
            self.name(p, ([m * x, -y, nz], 13.0), text, false, &mut taken);
        }
        for (m, text) in marks[2] {
            self.name(p, ([nx, -y, m * z], 15.0), text, false, &mut taken);
        }
        self.name(p, ([0.0, -y, nz], 28.0), names[0], true, &mut taken);
        self.name(p, ([nx, -y, 0.0], 30.0), names[2], true, &mut taken);
        let q = self.at([corner.0, y, corner.1]);
        word(p, q - Vec2::new(6.0, 14.0), Align2::RIGHT_CENTER, names[1]);
    }
}

/// A surface over the floor, drawn from the back to the front, so nearer parts hide
/// the ones behind. Every `columns`th line across is drawn. Gives the row and column
/// that is really seen under the mouse.
fn surface(
    p: &egui::Painter,
    eye: &Eye,
    net: &[Vec<Knot>],
    columns: usize,
    colours: Colours,
    mouse: Option<Pos2>,
) -> Option<(usize, usize)> {
    let (rows, wide) = (net.len(), net[0].len());
    let (nx, nz) = eye.near();
    // rows go away from the viewer or towards him, columns likewise
    let order = |n: usize, back: bool| -> Vec<usize> {
        if back {
            (0..n - 1).rev().collect()
        } else {
            (0..n - 1).collect()
        }
    };
    let (rows, wide) = (order(rows, nz > 0.0), order(wide, nx < 0.0));
    let tone = |v: f32| {
        let [r, g, b] = colours.at(v);
        Color32::from_rgb(r, g, b)
    };
    let fill = |v: f32| stage::deep().lerp_to_gamma(tone(v), (v * 1.4).min(0.85));
    let edge = |v: f32| stage::line().lerp_to_gamma(tone((v + 0.2).min(1.0)), v.sqrt());
    let mut m = epaint::Mesh::default();
    let mut under = None;
    for i in rows {
        for j in &wide {
            let j = *j;
            let c = [net[i][j], net[i][j + 1], net[i + 1][j + 1], net[i + 1][j]];
            if mouse.is_some_and(|q| inside(c.map(|k| k.0), q)) {
                under = Some((i, j));
            }
            let base = m.vertices.len() as u32;
            for (q, _, v) in c {
                m.colored_vertex(q, fill(v));
            }
            m.add_triangle(base, base + 1, base + 2);
            m.add_triangle(base, base + 2, base + 3);
            thread(&mut m, (c[0].0, edge(c[0].2)), (c[1].0, edge(c[1].2)));
            if j % columns == 0 {
                thread(&mut m, (c[0].0, edge(c[0].2)), (c[3].0, edge(c[3].2)));
            }
        }
    }
    p.add(m);
    let ((i, j), mouse) = (under?, mouse?);
    [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)]
        .into_iter()
        .min_by(|a, b| {
            let far = |c: &(usize, usize)| net[c.0][c.1].0.distance(mouse);
            far(a).total_cmp(&far(b))
        })
}

/// Whether a point lies in a field of the net, which may be seen from both sides.
fn inside(c: [Pos2; 4], q: Pos2) -> bool {
    let side = |a: Pos2, b: Pos2| (b - a).x * (q - a).y - (b - a).y * (q - a).x;
    let part = |a: Pos2, b: Pos2, c: Pos2| {
        let s = [side(a, b), side(b, c), side(c, a)];
        s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
    };
    part(c[0], c[1], c[2]) || part(c[0], c[2], c[3])
}

/// A curve through points with a colour for each.
fn curve(p: &egui::Painter, points: impl Iterator<Item = (Pos2, Color32)>) {
    let mut m = epaint::Mesh::default();
    let mut last = None;
    for now in points {
        if let Some(before) = last {
            thread(&mut m, before, now);
        }
        last = Some(now);
    }
    p.add(m);
}

/// Place from 0 to 1 of a level.
fn high(db: f32) -> f32 {
    (1.0 - db / FLOOR).clamp(0.0, 1.0)
}

fn hertz(hz: f32) -> String {
    match hz {
        f if f >= 1e4 => format!("{:.1} kHz", f / 1e3),
        f if f >= 1e3 => format!("{:.2} kHz", f / 1e3),
        f => format!("{f:.0} Hz"),
    }
}

/// A number with a real minus sign and always with its sign.
fn signed(v: f32, digits: usize) -> String {
    let s = format!("{:.digits$}", v.abs());
    let zero = s.chars().all(|c| c == '0' || c == '.');
    format!("{}{s}", if v < 0.0 && !zero { "\u{2212}" } else { "+" })
}

fn level(db: f32) -> String {
    if db <= -119.0 {
        return "silent".into();
    }
    let sign = if db < -0.05 { "\u{2212}" } else { "" };
    format!("{sign}{:.1} dB", db.abs())
}

/// Words for minus, zero and plus a value on an axis.
struct Marks(String, String);

impl Marks {
    fn new(v: f32) -> Marks {
        Marks(format!("\u{2212}{v}"), v.to_string())
    }
    fn at(&self, place: f32) -> [(f32, &str); 3] {
        [(-place, &self.0), (0.0, "0"), (place, &self.1)]
    }
}

/// The point under the mouse, if there is one.
fn nearest(points: impl Iterator<Item = (Pos2, f32)>, mouse: Option<Pos2>) -> Option<usize> {
    let mouse = mouse?;
    points
        .enumerate()
        .map(|(i, (q, near))| (i, q.distance(mouse), near))
        .filter(|(_, d, _)| *d < 18.0)
        // of two at the same place the one in front
        .min_by(|a, b| (a.1 - a.2 * 3.0).total_cmp(&(b.1 - b.2 * 3.0)))
        .map(|(i, ..)| i)
}

/// Rows of the waterfall by their number, the newest first.
#[derive(Default)]
struct Rows {
    file: u64,
    newest: u64,
    rows: VecDeque<Vec<(f32, f32)>>,
}

/// The next round number for the end of an axis.
fn round_up(v: f32) -> f32 {
    const ROUND: [f32; 12] = [
        0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.4, 0.6, 1.0, 1.4, 2.0,
    ];
    ROUND.into_iter().find(|r| *r >= v).unwrap_or(2.0)
}

/// A piece of the wave that is held on the screen.
struct Piece {
    file: u64,
    end: u64,
    /// Real and imaginary part, or left and right.
    s: Vec<[f32; 2]>,
    /// Delay of the phase space in samples.
    delay: usize,
    /// Full height, a round number.
    scale: f32,
}

/// A piece with how much of it is seen and the first sample of its window.
type Seen = (Rc<Piece>, f32, usize);

/// Follows a level calmly for `dt` seconds.
fn follow(old: f32, new: f32, dt: f32) -> f32 {
    if new > old {
        let old = old.max(FLOOR);
        old + (new - old) * (1.0 - (-dt / RISE).exp())
    } else {
        new.max(old - FALL * dt)
    }
}

pub struct Science {
    small: Analyser,
    short: Analyser,
    long: Analyser,
    rows: Rows,
    /// The piece on the screen and the one that fades away.
    piece: Option<Rc<Piece>>,
    before: Option<Rc<Piece>>,
    /// Calmed levels of the stereo field and of the notes.
    summits: Vec<Vec<(f32, f32)>>,
    tones: Vec<Option<Tone>>,
    look: Look,
    /// File and last sample of what is on the screen, seconds since the last picture.
    seen: (u64, u64),
    dt: f32,
    /// When the numbers were renewed, and whether the mouse points at a value.
    read: (u64, u64),
    pointed: bool,
    /// What stands above the picture.
    pub text: String,
}

impl Default for Science {
    fn default() -> Science {
        Science {
            small: Analyser::new(spectrum::SIZE),
            short: Analyser::new(SHORT),
            long: Analyser::new(LONG),
            rows: Rows::default(),
            piece: None,
            before: None,
            summits: Vec::new(),
            tones: Vec::new(),
            look: Look::default(),
            seen: (0, 0),
            dt: 0.0,
            read: (0, 0),
            pointed: false,
            text: String::new(),
        }
    }
}

impl Science {
    /// Draws a measurement into `r`, which zoom and pulling have changed already.
    pub fn show(
        &mut self,
        p: &egui::Painter,
        r: Rect,
        (look, colours): (Look, Colours),
        engine: Option<&Engine>,
        turn: Vec2,
        mouse: Option<Pos2>,
    ) {
        let Some(e) = engine else {
            return;
        };
        let wide = (r.width() / r.height() * 0.5).clamp(1.0, 2.0);
        let eye =
            |half: [f32; 3], yaw: f32, pitch: f32| Eye::new(r, half, yaw - turn.x, pitch + turn.y);
        let fresh = self.look != look;
        if fresh {
            self.look = look;
            (self.piece, self.before) = (None, None);
            self.summits.clear();
            self.tones.clear();
        }
        let (file, end, _) = e.history(0);
        // the first picture shows the levels at once
        self.dt = if fresh || file != self.seen.0 || end < self.seen.1 {
            10.0
        } else {
            (end - self.seen.1) as f32 / RATE
        };
        self.seen = (file, end);
        let pointed = std::mem::take(&mut self.pointed);
        let text = match look {
            Look::Waterfall => {
                self.waterfall(p, eye([wide, 0.42, 1.0], 0.3, 0.5), colours, e, mouse)
            }
            Look::Field => self.field(p, eye([1.1, 0.42, 1.0], 0.45, 0.6), colours, e, mouse),
            Look::Helix => self.helix(p, eye([0.8, 1.0, 0.8], 0.3, 0.3), e, mouse),
            Look::Phase => self.phase(p, eye([1.0; 3], 0.5, 0.4), e, mouse),
            Look::Analytic => self.wave(p, eye([wide, 0.8, 0.8], 0.4, 0.35), e, mouse),
            _ => self.trace(p, eye([0.8, 0.8, wide], 0.95, 0.35), e, mouse),
        };
        // numbers that change with every picture cannot be read
        let old = file != self.read.0 || end < self.read.1 || end - self.read.1 >= READ;
        if fresh || old || pointed || self.pointed || self.text.is_empty() {
            self.text = text;
            self.read = (file, end);
        }
    }

    /// The pieces to draw, the one that fades away first. `n` samples are in view.
    fn pieces(&mut self, e: &Engine, n: usize) -> Vec<Seen> {
        const MOST: usize = 800;
        const GLIDE: usize = ((HOLD + FADE) / SLOW) as usize;
        let (file, end) = self.seen;
        let next = self
            .piece
            .as_ref()
            .is_none_or(|p| p.file != file || end < p.end || end - p.end >= HOLD);
        if next {
            let (file, end, s) = e.history(BLOCK);
            if s.len() == BLOCK {
                let of = |f: fn(&[f32; 2]) -> f32| {
                    signal::analytic(&s.iter().map(f).collect::<Vec<_>>(), CALM)
                };
                let (s, both) = if self.look == Look::Trace {
                    let (l, r) = (of(|v| v[0]), of(|v| v[1]));
                    (l.iter().zip(&r).map(|(l, r)| [l[0], r[0]]).collect(), false)
                } else {
                    (of(|v| (v[0] + v[1]) / 2.0), true)
                };
                let from = BLOCK - REST - GLIDE - n - 2 * MOST;
                let used = &s[from..BLOCK - REST];
                let mixed: Vec<f32> = used.iter().map(|v| v[0]).collect();
                let delay = signal::delay(&mixed, MOST).unwrap_or(1.0).round() as usize;
                let far = |v: &[f32; 2]| {
                    if self.look == Look::Phase {
                        v[0].abs()
                    } else if both {
                        v[0].hypot(v[1])
                    } else {
                        v[0].abs().max(v[1].abs())
                    }
                };
                let highest = used.iter().map(far).fold(0.0, f32::max);
                let new = Piece {
                    file,
                    end,
                    s,
                    delay: delay.clamp(1, MOST),
                    scale: round_up(highest),
                };
                self.before = self.piece.replace(Rc::new(new));
            }
        }
        let Some(now) = &self.piece else {
            return Vec::new();
        };
        let age = |p: &Piece| end.saturating_sub(p.end).min(HOLD + FADE);
        let from = |p: &Piece| BLOCK - REST - GLIDE - n + (age(p) / SLOW) as usize;
        let mut seen = 1.0;
        let mut all = Vec::new();
        if let Some(old) = &self.before {
            let t = (age(now) as f32 / FADE as f32).min(1.0);
            seen = t * t * (3.0 - 2.0 * t);
            if seen < 1.0 {
                all.push((old.clone(), 1.0 - seen, from(old)));
            }
        }
        all.push((now.clone(), seen, from(now)));
        all
    }

    fn waterfall(
        &mut self,
        p: &egui::Painter,
        eye: Eye,
        colours: Colours,
        e: &Engine,
        mouse: Option<Pos2>,
    ) -> String {
        let (file, end) = self.seen;
        let newest = end / HOP;
        let old = &mut self.rows;
        if old.file != file || newest < old.newest {
            *old = Rows {
                file,
                newest: newest.saturating_sub(DEEP as u64 + 1),
                rows: VecDeque::new(),
            };
        }
        let missing = (newest - old.newest).min(DEEP as u64 + 1);
        old.newest = newest;
        if missing > 0 {
            let need = spectrum::SIZE + (missing * HOP) as usize;
            let (_, end, s) = e.history(need);
            for i in (0..missing).rev() {
                // each row ends at a whole multiple of the hop
                let cut = (end - (newest - i) * HOP) as usize;
                let part = &s[..s.len().saturating_sub(cut)];
                let row = if part.is_empty() {
                    vec![(-120.0, 0.0); WIDE]
                } else {
                    let power = self.small.both(part);
                    let mean: Vec<f32> = power.iter().map(|[l, r]| (l + r) / 2.0).collect();
                    spectrum::bands(&mean, WIDE, HEARING.0, HEARING.1)
                };
                self.rows.rows.push_front(row);
            }
            self.rows.rows.truncate(DEEP + 1);
        }

        let [x, y, z] = eye.half;
        let place = |hz: f32| (hz / HEARING.0).ln() / (HEARING.1 / HEARING.0).ln() * 2.0 - 1.0;
        let hz = [
            (50.0, "50"),
            (200.0, "200"),
            (1e3, "1k"),
            (5e3, "5k"),
            (20e3, "20k"),
        ]
        .map(|(f, s)| (place(f), s));
        let long = DEEP as f32 * HOP as f32 / RATE;
        let back = |s: f32| 1.0 - 2.0 * s / long;
        let time = [
            (back(0.0), "0"),
            (back(1.0), "\u{2212}1"),
            (back(2.0), "\u{2212}2"),
            (back(3.0), "\u{2212}3"),
            (back(4.0), "\u{2212}4"),
        ];
        let db = [-80.0, -60.0, -40.0, -20.0, 0.0].map(|d| high(d) * 2.0 - 1.0);
        let db = [
            (db[0], "\u{2212}80"),
            (db[1], "\u{2212}60"),
            (db[2], "\u{2212}40"),
            (db[3], "\u{2212}20"),
            (db[4], "0"),
        ];
        eye.axes(p, [&hz, &db, &time], ["Hz", "dB", "s"]);

        let rows = &self.rows.rows;
        if rows.len() < 2 {
            return String::new();
        }
        let lead = (end % HOP) as f32 / HOP as f32;
        let net: Vec<Vec<Knot>> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let deep = z * (1.0 - 2.0 * ((i as f32 + lead) / DEEP as f32).min(1.0));
                row.iter()
                    .enumerate()
                    .map(|(j, (db, _))| {
                        let v = high(*db);
                        let along = (j as f32 + 0.5) / WIDE as f32 * 2.0 - 1.0;
                        let (q, near) = eye.see([along * x, (v * 2.0 - 1.0) * y, deep]);
                        (q, near, v)
                    })
                    .collect()
            })
            .collect();
        let (i, j, under) = match surface(p, &eye, &net, 6, colours, mouse) {
            Some((i, j)) => (i, j, true),
            // otherwise the loudest pitch now
            None => {
                let j = (0..WIDE).max_by(|a, b| rows[0][*a].0.total_cmp(&rows[0][*b].0));
                (0, j.unwrap_or(0), false)
            }
        };
        let (db, f) = rows[i][j];
        if under {
            mark(p, net[i][j].0);
            self.pointed = true;
            let ago = (i as f32 + lead) * HOP as f32 / RATE;
            let (note, _) = spectrum::note(f.max(1.0));
            format!("{} ({note})   {}   \u{2212}{ago:.2} s", hertz(f), level(db))
        } else {
            format!("Loudest: {}   {}", hertz(f), level(db))
        }
    }

    fn field(
        &mut self,
        p: &egui::Painter,
        eye: Eye,
        colours: Colours,
        e: &Engine,
        mouse: Option<Pos2>,
    ) -> String {
        let (_, _, s) = e.history(spectrum::SIZE);
        let new = spectrum::field(&self.small.both(&s), ROWS, SIDES, FIELD.0, FIELD.1);
        self.summits.resize(ROWS, vec![(-120.0, 0.0); SIDES]);
        let dt = self.dt;
        for (old, new) in self.summits.iter_mut().flatten().zip(new.iter().flatten()) {
            // a summit that sinks keeps its frequency
            let hz = if new.0 > FLOOR { new.1 } else { old.1 };
            *old = (follow(old.0, new.0, dt), hz);
        }
        let f = &self.summits;
        let [x, y, z] = eye.half;
        // low notes in front
        let place = |hz: f32| 1.0 - 2.0 * (hz / FIELD.0).ln() / (FIELD.1 / FIELD.0).ln();
        let hz =
            [(100.0, "100"), (500.0, "500"), (2e3, "2k"), (1e4, "10k")].map(|(f, s)| (place(f), s));
        let side = [
            (-1.0, "L"),
            (-0.5, ""),
            (0.0, "Middle"),
            (0.5, ""),
            (1.0, "R"),
        ];
        let db = [
            (-1.0, "\u{2212}80"),
            (-0.5, "\u{2212}60"),
            (0.0, "\u{2212}40"),
            (0.5, "\u{2212}20"),
            (1.0, "0"),
        ];
        eye.axes(p, [&side, &db, &hz], ["", "dB", "Hz"]);
        let net: Vec<Vec<Knot>> = f
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let deep = z * (1.0 - 2.0 * (i as f32 + 0.5) / ROWS as f32);
                (0..SIDES)
                    .map(|j| {
                        // slopes beside each summit, so it can be seen; its height is
                        // the measured one
                        let db = (0..SIDES)
                            .map(|k| row[k].0 - 4.0 * (k.abs_diff(j) as f32).powf(1.6))
                            .fold(-120.0, f32::max);
                        let v = high(db);
                        let across = j as f32 / (SIDES - 1) as f32 * 2.0 - 1.0;
                        let (q, near) = eye.see([across * x, (v * 2.0 - 1.0) * y, deep]);
                        (q, near, v)
                    })
                    .collect()
            })
            .collect();
        let seen = surface(p, &eye, &net, 4, colours, mouse);
        // only summits can be read, not their slopes
        let real: Vec<(usize, usize)> = (0..ROWS)
            .flat_map(|i| (0..SIDES).map(move |j| (i, j)))
            .filter(|(i, j)| f[*i][*j].0 > FLOOR)
            .collect();
        // the summit whose slope is under the mouse
        let under = seen.and_then(|(i, j)| {
            let near = |c: &&(usize, usize)| c.0.abs_diff(i) <= 2 && c.1.abs_diff(j) <= 6;
            let db = |c: &(usize, usize)| f[c.0][c.1].0;
            let around = real.iter().filter(near);
            around.max_by(|a, b| db(a).total_cmp(&db(b))).copied()
        });
        let loudest = real
            .iter()
            .max_by(|a, b| f[a.0][a.1].0.total_cmp(&f[b.0][b.1].0))
            .copied();
        let Some((i, j)) = under.or(loudest) else {
            return "Silent".into();
        };
        if under.is_some() {
            mark(p, net[i][j].0);
            self.pointed = true;
        }
        let (db, hz) = f[i][j];
        let side = (j as f32 / (SIDES - 1) as f32 * 2.0 - 1.0) * 100.0;
        let side = match side.round() as i32 {
            0 => "middle".into(),
            s if s < 0 => format!("{} % left", -s),
            s => format!("{s} % right"),
        };
        let what = if under.is_some() { "" } else { "Loudest: " };
        format!("{what}{}   {side}   {}", hertz(hz), level(db))
    }

    fn helix(&mut self, p: &egui::Painter, eye: Eye, e: &Engine, mouse: Option<Pos2>) -> String {
        const NAMES: [&str; 12] = [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ];
        const BOTTOM: f32 = -60.0;
        let (_, _, s) = e.history(LONG);
        let mean = |a: &Analyser| -> Vec<f32> {
            let power = a.both(&s);
            power.iter().map(|[l, r]| (l + r) / 2.0).collect()
        };
        // from C5 on the short window is enough
        let low = 36;
        let mut tones: Vec<Option<Tone>> = spectrum::tones(&mean(&self.long), FIRST, low);
        tones.extend(spectrum::tones(
            &mean(&self.short),
            FIRST + low as i32,
            NOTES - low,
        ));
        self.tones.resize(NOTES, None);
        let dt = self.dt;
        for (old, new) in self.tones.iter_mut().zip(tones) {
            let from = old.map_or(FLOOR, |t| t.db);
            let db = follow(from, new.map_or(-120.0, |t| t.db), dt);
            *old = new
                .or(*old)
                .map(|t| Tone { db, ..t })
                .filter(|_| db > FLOOR);
        }
        let tones = &self.tones;

        let [x, y, _] = eye.half;
        let place = |note: f32, far: f32| {
            let (s, c) = (note / 12.0 * TAU).sin_cos();
            let up = note / (NOTES - 1) as f32 * 2.0 - 1.0;
            [s * x * far, up * y, c * x * far]
        };
        let thin = Stroke::new(1.0_f32, stage::muted().gamma_multiply(0.3));
        for (i, name) in NAMES.iter().enumerate() {
            // the same note of every octave stands on one line
            let foot = place(i as f32, 1.0);
            let q = [
                eye.at([foot[0], -y, foot[2]]),
                eye.at([foot[0], y, foot[2]]),
            ];
            p.line_segment(q, thin);
            let out = eye.at([foot[0] * 1.17, -y * 1.06, foot[2] * 1.17]);
            word(p, out, Align2::CENTER_CENTER, name);
        }
        p.line_segment([eye.at([0.0, -y, 0.0]), eye.at([0.0, y, 0.0])], thin);
        curve(
            p,
            (0..=(NOTES - 1) * 4).map(|i| {
                let (q, near) = eye.see(place(i as f32 / 4.0, 1.0));
                (q, stage::muted().gamma_multiply(0.45 + 0.35 * near))
            }),
        );
        for octave in 0..NOTES / 12 {
            let q = eye.at(place((octave * 12) as f32, 1.12));
            word(p, q, Align2::CENTER_CENTER, &format!("C{}", octave + 2));
        }
        let mut points: Vec<(usize, Pos2, f32)> = (0..NOTES)
            .map(|i| {
                let (q, near) = eye.see(place(i as f32, 1.0));
                (i, q, near)
            })
            .collect();
        points.sort_by(|a, b| a.2.total_cmp(&b.2));
        for (i, q, _) in &points {
            let v = tones[*i].map_or(0.0, |t| (1.0 - t.db / BOTTOM).clamp(0.0, 1.0));
            if v == 0.0 {
                p.circle_filled(*q, 1.6, stage::muted().gamma_multiply(0.7));
                continue;
            }
            let c = stage::accent().lerp_to_gamma(LIGHT, v * v);
            let up = place(*i as f32, 1.0)[1];
            let spoke = Stroke::new(1.2_f32, stage::accent().gamma_multiply(0.6 * v));
            p.line_segment([eye.at([0.0, up, 0.0]), *q], spoke);
            p.circle_filled(*q, 3.0 + 11.0 * v, stage::accent().gamma_multiply(0.22));
            p.circle_filled(*q, 1.6 + 6.5 * v, c);
        }

        let tell = |i: usize| {
            let name = format!("{}{}", NAMES[i % 12], i / 12 + 2);
            let exact = 440.0 * 2f32.powf((FIRST + i as i32 - 69) as f32 / 12.0);
            match tones[i] {
                Some(t) => format!(
                    "{name}   {:.1} Hz   {} cents   {}",
                    exact * 2f32.powf(t.cents / 1200.0),
                    signed(t.cents, 0),
                    level(t.db)
                ),
                None => format!("{name}   {exact:.1} Hz   silent"),
            }
        };
        if let Some(n) = nearest(points.iter().map(|k| (k.1, k.2)), mouse) {
            mark(p, points[n].1);
            self.pointed = true;
            return tell(points[n].0);
        }
        let mut loud: Vec<usize> = (0..NOTES)
            .filter(|i| tones[*i].is_some_and(|t| t.db > BOTTOM))
            .collect();
        let db = |i: &usize| tones[*i].map_or(-120.0, |t| t.db);
        loud.sort_by(|a, b| db(b).total_cmp(&db(a)));
        match loud.first() {
            Some(i) => format!("Loudest: {}", tell(*i)),
            None => "Silent".into(),
        }
    }

    fn phase(&mut self, p: &egui::Painter, eye: Eye, e: &Engine, mouse: Option<Pos2>) -> String {
        let n = (PHASE * RATE) as usize;
        let all = self.pieces(e, n);
        let Some((now, _, from)) = all.last() else {
            return String::new();
        };
        let (up, flat) = (Marks::new(now.scale), Marks::new(now.scale / 2.0));
        let (up, flat) = (up.at(1.0), flat.at(0.5));
        let names = ["x(t)", "x(t \u{2212} \u{3c4})", "x(t \u{2212} 2\u{3c4})"];
        eye.axes(p, [&flat, &up, &flat], names);
        let at = |a: &Piece, i: usize| [a.s[i][0], a.s[i - a.delay][0], a.s[i - 2 * a.delay][0]];
        let mut points = Vec::new();
        for (a, seen, from) in &all {
            points = (0..=n / STEP)
                .map(|i| eye.see(at(a, from + i * STEP).map(|v| v / a.scale)))
                .collect();
            let last = points.len() as f32;
            let line = points
                .iter()
                .enumerate()
                .map(|(i, (q, near)): (_, &(Pos2, f32))| {
                    let new = i as f32 / last;
                    let c = stage::accent().lerp_to_gamma(LIGHT, new * new);
                    let near = (1.0 + 0.25 * near).min(1.2);
                    (
                        *q,
                        c.gamma_multiply(ends(new) * (0.35 + 0.5 * new) * near * seen),
                    )
                });
            curve(p, line);
        }
        let tau = now.delay as f32 / RATE * 1e3;
        if let Some(i) = nearest(points.iter().copied(), mouse) {
            mark(p, points[i].0);
            self.pointed = true;
            let [a, b, c] = at(now, from + i * STEP).map(|v| signed(v, 3));
            return format!("{a}   {b}   {c}   \u{3c4} = {tau:.2} ms");
        }
        format!("\u{3c4} = {tau:.2} ms   up to {CALM} Hz   {SLOW}x slower   full scale = 1")
    }

    fn wave(&mut self, p: &egui::Painter, eye: Eye, e: &Engine, mouse: Option<Pos2>) -> String {
        let n = (WAVE * RATE) as usize;
        let all = self.pieces(e, n);
        let Some((now, _, from)) = all.last() else {
            return String::new();
        };
        let size = |v: [f32; 2]| v[0].hypot(v[1]);
        let [x, _, z] = eye.half;
        let texts = ["0", "5", "10", "15", "20", "25"];
        let time: Vec<(f32, &str)> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| (i as f32 * 0.4 - 1.0, *t))
            .collect();
        let (up, flat) = (Marks::new(now.scale), Marks::new(now.scale / 2.0));
        let (up, flat) = (up.at(1.0), flat.at(0.5));
        eye.axes(p, [&time, &up, &flat], ["ms", "real", "imaginary"]);
        let along = |i: usize| ((i * STEP) as f32 / n as f32 * 2.0 - 1.0) * x;
        let (_, nz) = eye.near();
        p.line_segment(
            [eye.at([-x, 0.0, 0.0]), eye.at([x, 0.0, 0.0])],
            Stroke::new(1.0_f32, stage::muted().gamma_multiply(0.6)),
        );
        let mut points: Vec<(Pos2, f32)> = Vec::new();
        for (a, seen, from) in &all {
            let k = 0.8 / a.scale;
            let at = |i: usize| a.s[from + i * STEP];
            let faint = |i: usize| seen * ends((i * STEP) as f32 / n as f32);
            let shade = |i: usize, up: f32, deep: f32, c: Color32| {
                (eye.at([along(i), up, deep]), c.gamma_multiply(faint(i)))
            };
            // the wave itself as a shadow on the wall behind
            let grey = stage::muted().gamma_multiply(0.55);
            curve(p, (0..=n / STEP).map(|i| shade(i, at(i)[0] * k, -nz, grey)));
            points = (0..=n / STEP)
                .map(|i| eye.see([along(i), at(i)[0] * k, at(i)[1] * k]))
                .collect();
            let line = points.iter().enumerate().map(|(i, (q, near))| {
                let v = size(at(i)) / a.scale;
                let c = stage::accent().lerp_to_gamma(LIGHT, v * v);
                let near = (0.65 + 0.35 * near / z).clamp(0.3, 1.0);
                (*q, c.gamma_multiply(near * faint(i)))
            });
            curve(p, line);
            let warm = Color32::from_rgb(245, 178, 76).gamma_multiply(0.85);
            for sign in [1.0, -1.0] {
                let edge = |i: usize| shade(i, sign * size(at(i)) * k, 0.0, warm);
                curve(p, (0..=n / STEP).map(edge));
            }
        }
        let db = |v: f32| 20.0 * v.max(1e-6).log10();
        if let Some(i) = nearest(points.iter().copied(), mouse) {
            mark(p, points[i].0);
            self.pointed = true;
            let j = from + i * STEP;
            let angle = |v: [f32; 2]| v[1].atan2(v[0]);
            let step = (angle(now.s[j + 1]) - angle(now.s[j - 1]) + PI).rem_euclid(TAU) - PI;
            return format!(
                "{:.2} ms   real {}   imaginary {}   envelope {}   {} now",
                (i * STEP) as f32 / RATE * 1e3,
                signed(now.s[j][0], 3),
                signed(now.s[j][1], 3),
                level(db(size(now.s[j]))),
                hertz((step / 2.0 / TAU * RATE).max(0.0)),
            );
        }
        let top = now.s[*from..=from + n].iter().map(|v| size(*v));
        format!(
            "Highest envelope {}   up to {CALM} Hz   {SLOW}x slower",
            level(db(top.fold(0.0, f32::max)))
        )
    }

    fn trace(&mut self, p: &egui::Painter, eye: Eye, e: &Engine, mouse: Option<Pos2>) -> String {
        let n = (TRACE * RATE) as usize;
        let all = self.pieces(e, n);
        let Some((now, _, from)) = all.last() else {
            return String::new();
        };
        let [x, y, z] = eye.half;
        // left and right on the diagonals like on a vector scope: equal sound of both
        // channels goes up and down, opposite sound sideways
        let place = |[l, r]: [f32; 2], deep: f32| [(r - l) * 0.5 * x, (l + r) * 0.5 * y, deep];
        let time = [
            (1.0, "60"),
            (1.0 / 3.0, "40"),
            (-1.0 / 3.0, "20"),
            (-1.0, "0"),
        ];
        eye.axes(p, [&[(0.0, "")], &[(0.0, "")], &time], ["", "", "ms"]);
        let thin = Stroke::new(1.0_f32, stage::muted().gamma_multiply(0.6));
        let mut names = Vec::new();
        for deep in [-z, z] {
            for (v, name) in [([1.0, 0.0], "L"), ([0.0, 1.0], "R")] {
                let ends = [place(v, deep), place(v.map(|a: f32| -a), deep)];
                p.line_segment(ends.map(|q| eye.at(q)), thin);
                names.push((ends[0], name));
            }
        }
        let mut points: Vec<(Pos2, f32)> = Vec::new();
        for (a, seen, from) in &all {
            points = (0..=n / STEP)
                .map(|i| {
                    let deep = ((i * STEP) as f32 / n as f32 * 2.0 - 1.0) * z;
                    eye.see(place(a.s[from + i * STEP].map(|v| v / a.scale), deep))
                })
                .collect();
            let last = points.len() as f32;
            let line = points.iter().enumerate().map(|(i, (q, _))| {
                let new = i as f32 / last;
                let c = stage::accent().lerp_to_gamma(LIGHT, new * new);
                (*q, c.gamma_multiply(ends(new) * (0.45 + 0.5 * new) * seen))
            });
            curve(p, line);
        }
        for (at, name) in names {
            let q = eye.at(at) - Vec2::new(0.0, 9.0);
            p.text(
                q,
                Align2::CENTER_CENTER,
                name,
                theme::strong(13.0),
                stage::text(),
            );
        }
        let scale = now.scale;
        if let Some(i) = nearest(points.iter().copied(), mouse) {
            mark(p, points[i].0);
            self.pointed = true;
            let at = (i * STEP) as f32 / RATE * 1e3;
            let [l, r] = now.s[from + i * STEP].map(|v| signed(v, 3));
            return format!("{at:.1} ms   L {l}   R {r}   edge = {scale}");
        }
        let (_, _, s) = e.history((TOGETHER * RATE) as usize);
        let c = signal::correlation(&s).map_or("\u{2013}".into(), |c| signed(c, 2));
        let [l, r] = signal::rms_db(&s).map(level);
        format!("Correlation {c}   L {l}   R {r}   edge = {scale}")
    }
}

/// Curves begin and end softly, so nothing jumps where they glide in and out.
fn ends(along: f32) -> f32 {
    (along.min(1.0 - along) * 12.0 + 0.1).clamp(0.0, 1.0)
}

fn mark(p: &egui::Painter, q: Pos2) {
    p.circle_stroke(q, 6.0, Stroke::new(1.5_f32, LIGHT));
}

/// The measured values on a dark ground, in the upper left or right corner of `r`.
pub fn paint_text(p: &egui::Painter, r: Rect, right: bool, name: &str, text: &str) {
    let title = p.layout_no_wrap(name.into(), theme::strong(13.0), stage::text());
    let g = p.layout(
        text.into(),
        FontId::proportional(13.0),
        stage::text(),
        (r.width() - 16.0).max(80.0),
    );
    let size = Vec2::new(
        g.size().x.max(title.size().x),
        g.size().y + title.size().y + 2.0,
    );
    let x = if right {
        r.right() - size.x - 8.0
    } else {
        r.left() + 8.0
    };
    let at = Pos2::new(x, r.top() + 6.0);
    let ground = Rect::from_min_size(at, size).expand2(Vec2::new(8.0, 5.0));
    p.add(Shape::rect_filled(
        ground,
        6.0,
        stage::bg().gamma_multiply(0.75),
    ));
    let below = at + Vec2::new(0.0, title.size().y + 2.0);
    p.galley(at, title, stage::text());
    p.galley(below, g, stage::text());
}
