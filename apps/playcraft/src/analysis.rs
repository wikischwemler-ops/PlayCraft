//! The panel with measured values and graphs of the current file, and their export
//! as a table.

use crate::app::{App, Mode};
use crate::theme;
use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    Ui, Vec2,
};
use pc_core::picture::Graph;
use pc_core::spectrum::{note, power_db, strongest};
use pc_core::time::{clock, clock_ms};
use pc_media::analysis::{
    scan_sound, scan_video, Job, PictureMeter, SoundMeter, SoundScan, VideoScan, FLOOR, HIGHEST,
    LOWEST, ROWS,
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
    spectrogram: Option<(usize, TextureHandle)>,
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
            scopes: None,
            pixel: None,
        }
    }

    fn reset(&mut self, of: Option<(PathBuf, Option<u32>)>) {
        *self = Analysis {
            open: self.open,
            tab: self.tab,
            size: self.size,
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
        o
    }
}

// ---- drawing ----

/// Dark to light in one colour, for amounts from 0 to 1.
fn shade(t: f32) -> Color32 {
    const LIGHT: Color32 = Color32::from_rgb(240, 255, 251);
    if t < 0.65 {
        PLOT.lerp_to_gamma(theme::ACCENT, t / 0.65)
    } else {
        theme::ACCENT.lerp_to_gamma(LIGHT, (t - 0.65) / 0.35)
    }
}

/// A graph with its two scales.
struct Axes {
    r: Rect,
    x: (f64, f64),
    y: (f64, f64),
    log: bool,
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
            theme::TEXT,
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

    fn row(&self, p: &egui::Painter, y: f64, label: &str) {
        let at = self.py(y);
        p.hline(self.r.x_range(), at, Stroke::new(1.0_f32, GRID));
        p.text(
            Pos2::new(self.r.left() - 5.0, at),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(12.0),
            theme::MUTED,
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
        let g = p.layout_no_wrap(label.into(), FontId::proportional(12.0), theme::MUTED);
        // the outer labels stay inside
        let left =
            (at - g.size().x / 2.0).clamp(self.r.left() - LEFT, self.r.right() + 6.0 - g.size().x);
        p.galley(Pos2::new(left, self.r.bottom() + 3.0), g, theme::MUTED);
    }

    fn times(&self, p: &egui::Painter, line: bool) {
        let (a, b) = self.x;
        let room = (b - a) / f64::from(self.r.width() / 80.0);
        let step = [
            1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0,
        ]
        .into_iter()
        .find(|s| *s >= room)
        .unwrap_or(3600.0);
        let mut t = (a / step).ceil() * step;
        while t <= b {
            let s = t.round() as u64;
            let label = if b >= 3600.0 {
                clock(t)
            } else {
                format!("{}:{:02}", s / 60, s % 60)
            };
            self.column(p, t, &label, line);
            t += step;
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
        let stroke = Stroke::new(1.5_f32, theme::ACCENT);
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
        for (x, y) in values {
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
            Stroke::new(1.5_f32, theme::MUTED),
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
        p.vline(
            self.px(t),
            self.r.y_range(),
            Stroke::new(1.5_f32, theme::TEXT),
        );
    }

    /// Cross under the mouse with a text; gives back a clicked place.
    fn hover(&self, ui: &Ui, id: &str, text: impl FnOnce(f64, f64) -> String) -> Option<f64> {
        let resp = ui.interact(self.r, ui.id().with(id), Sense::click());
        let at = resp.hover_pos()?;
        let p = ui.painter();
        let thin = Stroke::new(1.0_f32, theme::MUTED);
        p.vline(at.x, self.r.y_range(), thin);
        let x = self.at(at.x);
        let up = f64::from((self.r.bottom() - at.y) / self.r.height());
        let t = text(x, self.y.0 + (self.y.1 - self.y.0) * up);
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
        resp.clicked().then_some(x)
    }
}

/// Text on a plate, readable over every graph.
fn tag(p: &egui::Painter, at: Pos2, align: Align2, text: &str) {
    let g = p.layout_no_wrap(text.into(), FontId::proportional(13.0), theme::TEXT);
    let r = align.anchor_size(at, g.size() + Vec2::new(10.0, 4.0));
    p.rect_filled(r, 4.0, theme::BG.gamma_multiply(0.88));
    p.galley(r.min + Vec2::new(5.0, 2.0), g, theme::TEXT);
}

fn image(p: &egui::Painter, t: &TextureHandle, r: Rect) {
    let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    p.image(t.id(), r, all, Color32::WHITE);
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
                        let l = ui.label(RichText::new(*name).size(13.0).color(theme::MUTED));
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
                    .fill(theme::BAR)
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
        let narrow = ui.available_width() < if song { 580.0 } else { 780.0 };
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
                    theme::ACCENT
                } else {
                    theme::TEXT
                }))
                .fill(if on { theme::DEEP } else { theme::BAR });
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
                    theme::ACCENT,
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
            p.circle_stroke(at, 4.0, Stroke::new(1.0_f32, theme::MUTED));
            p.text(
                at + Vec2::new(7.0, 0.0),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.0),
                theme::TEXT,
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

        let all = right.max_rect();
        let ui = &*right;
        let p = ui.painter();
        let now = self.engine.as_ref().map_or(0.0, |e| e.position());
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
            let a = Axes::new(ui, r, name, (0.0, length), (0.0, max), false);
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
            let clicked = a.hover(ui, name, |x, _| match near(x) {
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
        go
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

        let all = right.max_rect();
        let ui = &*right;
        let p = ui.painter();
        let columns = s.columns.len() / ROWS;
        let old = self.analysis.spectrogram.as_ref().map(|t| t.0);
        if columns > 0 && old != Some(columns) {
            // graphics cards limit the size: long tracks share columns, the loudest shows
            let share = columns.div_ceil(4096);
            let wide = columns.div_ceil(share);
            let mut img = ColorImage::new([wide, ROWS], PLOT);
            let mut most = vec![0u8; ROWS];
            let shades: Vec<Color32> = (0..=255).map(|v| shade(v as f32 / 255.0)).collect();
            for (x, c) in s.columns.chunks(ROWS).enumerate() {
                if x % share == 0 {
                    most.fill(0);
                }
                for (y, v) in c.iter().enumerate() {
                    most[y] = most[y].max(*v);
                    let v = &most[y];
                    // -100 dB is dark, -10 dB is light
                    let db = FLOOR * (1.0 - f32::from(*v) / 255.0);
                    let t = ((db + 100.0) / 90.0).clamp(0.0, 1.0);
                    img.pixels[(ROWS - 1 - y) * wide + x / share] = shades[(t * 255.0) as usize];
                }
            }
            let t = ui
                .ctx()
                .load_texture("spectrogram", img, egui::TextureOptions::LINEAR);
            self.analysis.spectrogram = Some((columns, t));
        }
        let now = self.engine.as_ref().map_or(0.0, |e| e.position());
        let h = all.height() * 0.58;
        let (upper, lower) = all.split_top_bottom_at_y(all.top() + h);
        let mut go = None;

        let a = Axes::new(
            ui,
            upper,
            "Spectrogram: Hz over time, dark -100 dBFS to light -10 dBFS",
            (0.0, length),
            (0.0, 1.0),
            false,
        );
        if let Some((n, t)) = &self.analysis.spectrogram {
            let end = a.px((*n as f64 * s.column_seconds).min(length));
            image(
                p,
                t,
                Rect::from_min_max(a.r.min, Pos2::new(end, a.r.bottom())),
            );
        }
        let up = |hz: f64| (hz / f64::from(LOWEST)).ln() / f64::from(HIGHEST / LOWEST).ln();
        for (hz, l) in [(100.0, "100"), (1e3, "1k"), (1e4, "10k")] {
            a.row(p, up(hz), l);
        }
        a.times(p, false);
        a.playhead(p, now);
        let clicked = a.hover(ui, "spectrogram", |x, y| {
            let hz = f64::from(LOWEST) * f64::from(HIGHEST / LOWEST).powf(y);
            let c = (x / s.column_seconds) as usize;
            let row = ((y * ROWS as f64) as usize).min(ROWS - 1);
            let db = s
                .columns
                .get(c * ROWS + row)
                .map(|v| format!(", {:.0} dBFS", FLOOR * (1.0 - f32::from(*v) / 255.0)));
            format!("{}, {hz:.0} Hz{}", clock_ms(x), db.unwrap_or_default())
        });
        go = clicked.or(go);

        let a = Axes::new(
            ui,
            lower,
            "Momentary loudness in LUFS",
            (0.0, length),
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
        let clicked = a.hover(ui, "loudness", |x, _| {
            let i = ((x - 0.4) * 10.0).round();
            let v = (i >= 0.0).then(|| s.momentary.get(i as usize)).flatten();
            match v {
                Some(v) => format!("{}, {v:.1} LUFS", clock_ms(x)),
                None => clock_ms(x),
            }
        });
        clicked.or(go)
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
