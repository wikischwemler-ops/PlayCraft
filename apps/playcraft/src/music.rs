//! Songs: titles and covers read in the background, and the view with the cover
//! and the moving spectrum.

use crate::app::{wheel_turns, App, Mode, OVERLAY};
use crate::science;
use crate::theme::{self, Icon};
use crate::visual::{Visual, PITCH};
use eframe::egui::{
    self, epaint, Align2, Color32, FontId, Pos2, Rect, Sense, TextureHandle, Ui, Vec2,
};
use pc_core::config::Look;
use pc_core::playlist::file_name;
use pc_media::tags::{self, Cover, Tags};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use windows::Storage::Streams::RandomAccessStreamReference;

const COVER: u32 = 640;
/// Across the round cover in the corner.
const ROUND: f32 = 64.0;

enum Found {
    Tags(PathBuf, Tags),
    Cover(
        PathBuf,
        Option<(Cover, Option<RandomAccessStreamReference>)>,
    ),
}

/// The cover of the current song.
struct Picture {
    of: PathBuf,
    texture: Option<TextureHandle>,
    /// Average colour, for the background.
    tone: Color32,
}

pub struct Music {
    /// None: asked for, not there yet.
    tags: HashMap<PathBuf, Option<Tags>>,
    picture: Option<Picture>,
    /// For the media display of Windows, together with its song.
    pub thumbnail: Option<(PathBuf, RandomAccessStreamReference)>,
    ask_tags: Sender<PathBuf>,
    ask_cover: Sender<PathBuf>,
    found: Receiver<Found>,
    visual: Visual,
    pub small_bars: Vec<f32>,
}

impl Music {
    pub fn new(ctx: &egui::Context) -> Music {
        let (tx, found) = channel();
        // two threads, so a long list does not hold up the cover
        let worker = |job: fn(PathBuf) -> Found| {
            let (ask, asked) = channel::<PathBuf>();
            let (tx, ctx) = (tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                tags::init_thread();
                while let Ok(p) = asked.recv() {
                    if tx.send(job(p)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
            ask
        };
        Music {
            tags: HashMap::new(),
            picture: None,
            thumbnail: None,
            ask_tags: worker(|p| {
                let t = tags::read(&p).unwrap_or_default();
                Found::Tags(p, t)
            }),
            ask_cover: worker(|p| {
                let c = find_cover(&p).map(|c| {
                    let s = for_windows(&c).ok();
                    (c, s)
                });
                Found::Cover(p, c)
            }),
            found,
            visual: Visual::default(),
            small_bars: Vec::new(),
        }
    }

    /// Takes over what the threads have found.
    pub fn collect(&mut self, ctx: &egui::Context) {
        while let Ok(f) = self.found.try_recv() {
            match f {
                Found::Tags(p, t) => {
                    self.tags.insert(p, Some(t));
                }
                Found::Cover(p, c) => {
                    if self.picture.as_ref().is_none_or(|x| x.of != p) {
                        continue;
                    }
                    let Some((c, stream)) = c else { continue };
                    let img =
                        egui::ColorImage::from_rgba_unmultiplied([c.width, c.height], &c.rgba);
                    let texture = ctx.load_texture("cover", img, egui::TextureOptions::LINEAR);
                    self.thumbnail = stream.map(|s| (p.clone(), s));
                    self.picture = Some(Picture {
                        of: p,
                        texture: Some(texture),
                        tone: average(&c.rgba),
                    });
                }
            }
        }
    }

    /// Title and artist, once they are known. The first call asks for them.
    pub fn tags(&mut self, p: &Path) -> Option<&Tags> {
        if !self.tags.contains_key(p) {
            let _ = self.ask_tags.send(p.to_path_buf());
            self.tags.insert(p.to_path_buf(), None);
        }
        self.tags.get(p)?.as_ref()
    }

    /// The title from the file, otherwise the name of the file.
    pub fn title(&mut self, p: &Path) -> String {
        self.tags(p)
            .map(|t| t.title.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| {
                p.file_stem()
                    .map_or_else(|| file_name(p), |s| s.to_string_lossy().into_owned())
            })
    }

    fn picture(&mut self, p: &Path) -> (Option<egui::TextureId>, Vec2, Color32) {
        if self.picture.as_ref().is_none_or(|x| x.of != p) {
            let _ = self.ask_cover.send(p.to_path_buf());
            self.thumbnail = None;
            // songs of one album: the old cover stays until the new one is there
            let old = self.picture.take().filter(|x| x.of.parent() == p.parent());
            self.picture = Some(Picture {
                of: p.to_path_buf(),
                tone: old.as_ref().map_or(theme::DEEP, |o| o.tone),
                texture: None,
            });
        }
        match &self.picture {
            Some(x) => (
                x.texture.as_ref().map(|t| t.id()),
                x.texture
                    .as_ref()
                    .map_or(Vec2::splat(1.0), |t| t.size_vec2()),
                x.tone,
            ),
            None => (None, Vec2::splat(1.0), theme::DEEP),
        }
    }

    #[cfg(feature = "uitest")]
    pub fn describe(&self) -> String {
        format!(
            "cover={} bars={:.2}/{:.2} measured=[{}] future=[{}]",
            self.picture.as_ref().is_some_and(|p| p.texture.is_some()),
            self.visual.loudest(),
            self.small_bars.iter().fold(0.0f32, |a, b| a.max(*b)),
            self.visual.measured(),
            self.visual.told(),
        )
    }
}

/// The cover in the song, otherwise a picture beside it.
fn find_cover(p: &Path) -> Option<Cover> {
    tags::cover(p, COVER).ok().or_else(|| {
        let dir = p.parent()?;
        ["cover", "folder", "front"]
            .iter()
            .flat_map(|n| ["jpg", "jpeg", "png"].map(|e| dir.join(format!("{n}.{e}"))))
            .filter(|f| f.is_file())
            .find_map(|f| tags::picture(&f, COVER).ok())
    })
}

/// The cover as a PNG stream, the way the media display wants it.
fn for_windows(c: &Cover) -> anyhow::Result<RandomAccessStreamReference> {
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    let mut png = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(
        &mut png,
        &c.rgba,
        c.width as u32,
        c.height as u32,
        image::ExtendedColorType::Rgba8,
        image::ImageFormat::Png,
    )?;
    let s = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&s)?;
    w.WriteBytes(&png.into_inner())?;
    w.StoreAsync()?.get()?;
    w.DetachStream()?;
    s.Seek(0)?;
    Ok(RandomAccessStreamReference::CreateFromStream(&s)?)
}

fn average(rgba: &[u8]) -> Color32 {
    let mut sum = [0u64; 3];
    let points = rgba.as_chunks::<4>().0;
    for p in points {
        for (s, v) in sum.iter_mut().zip(p) {
            *s += u64::from(*v);
        }
    }
    let n = points.len().max(1) as u64;
    Color32::from_rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8)
}

impl App {
    /// The next of the moving pictures under a song.
    pub fn next_look(&mut self) {
        self.cfg.look = self.cfg.look.next();
        let name = self.cfg.look.name();
        if Visual::is_3d(self.cfg.look) {
            self.note(format!("{name} (pull to turn, Ctrl + wheel to zoom)"));
        } else {
            self.note(name);
        }
    }

    /// A large cover above the moving picture, or a small one in the corner again.
    pub fn toggle_cover(&mut self) {
        self.cfg.large_cover = !self.cfg.large_cover;
    }

    /// Turned and zoomed looks as at the start.
    pub fn reset_look(&mut self) {
        self.music.visual.reset(self.cfg.look);
    }

    fn look_menu(&mut self, ui: &mut Ui) {
        let mut done = false;
        ui.horizontal_top(|ui| {
            let kind = |l: Look| usize::from(l.is_measure()) + 2 * usize::from(l.is_future());
            for (i, head) in ["Looks", "Measurements in 3D", "Futuristic"]
                .into_iter()
                .enumerate()
            {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(head).color(theme::MUTED));
                    for look in Look::ALL {
                        if kind(look) != i {
                            continue;
                        }
                        let now = look == self.cfg.look;
                        if ui.selectable_label(now, look.name()).clicked() {
                            self.cfg.look = look;
                            done = true;
                        }
                    }
                    if i == 1 {
                        ui.separator();
                        let large = self.cfg.large_cover;
                        if ui
                            .selectable_label(large, "Large cover (Shift+V)")
                            .clicked()
                        {
                            self.toggle_cover();
                            done = true;
                        }
                        if ui.selectable_label(false, "Reset the view (0)").clicked() {
                            self.reset_look();
                            done = true;
                        }
                    }
                });
            }
        });
        if done {
            ui.close_menu();
        }
    }

    /// The place of the picture while a song plays.
    pub fn song(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let ctx = ui.ctx().clone();
        let Some(path) = self.list.current().cloned() else {
            return;
        };
        let title = self.music.title(&path);
        let t = self.music.tags(&path).cloned().unwrap_or_default();
        let (cover, shape, tone) = self.music.picture(&path);

        let resp = ui.interact(area, ui.id().with("song"), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, &title));
        self.song_mouse(&ctx, &resp);

        // background: the colour of the cover, fading out downwards
        let p = ui.painter().with_clip_rect(area);
        let upper = theme::BG.lerp_to_gamma(tone, 0.45);
        let mut m = epaint::Mesh::default();
        for (y, c) in [(area.top(), upper), (area.bottom(), theme::BG)] {
            m.colored_vertex(Pos2::new(area.left(), y), c);
            m.colored_vertex(Pos2::new(area.right(), y), c);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 2, 3);
        p.add(m);

        let mini = self.mode == Mode::Mini;
        let edge = if mini { 14.0 } else { 28.0 };
        let mut top = area.shrink(edge);
        if mini {
            // the buttons lie over the lower part
            top.max.y -= 84.0;
        } else if self.mode == Mode::Full {
            // they come and go, so the picture always leaves them their place
            top.max.y -= OVERLAY - 14.0;
        }
        let shown = !mini && self.failed.is_none() && area.height() > 260.0;
        let large = shown && !self.cfg.large_cover;
        // the measured values stand beside the title, or below it if there is no room
        let beside = top.width() >= 640.0;
        if shown {
            let mut r = top;
            if !large {
                let h = if Visual::is_tall(self.cfg.look) {
                    (area.height() * 0.46).clamp(60.0, 400.0)
                } else {
                    (area.height() * 0.28).clamp(60.0, 220.0)
                };
                r.min.y = r.max.y - h;
                top.max.y = r.min.y - 20.0;
            } else {
                let below = self.cfg.look.is_measure() && !beside;
                r.min.y += ROUND + if below { 62.0 } else { 12.0 };
            }
            r.max.y -= 18.0;
            // a click on the moving picture shows the next one
            let next = ui
                .interact(r, ui.id().with("look"), Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            next.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Next look of the music")
            });
            if large {
                // like a video: plays, pauses, full screen
                self.click(&ctx, &next);
            } else if next.clicked() {
                self.next_look();
            }
            next.context_menu(|ui| self.look_menu(ui));
            if Visual::is_3d(self.cfg.look) {
                if next.dragged_by(egui::PointerButton::Primary) {
                    self.music.visual.pull(self.cfg.look, next.drag_delta());
                }
                if let Some(at) = next.hover_pos().filter(|_| self.dialog.is_none()) {
                    for (n, keys) in wheel_turns(&ctx) {
                        if keys.ctrl {
                            self.music.visual.zoom(self.cfg.look, r, n, at);
                        }
                    }
                }
            }
            self.fine_drag(&next);
            let look = self.cfg.look;
            let ground = |y: f32| {
                upper.lerp_to_gamma(
                    theme::BG,
                    ((y - area.top()) / area.height()).clamp(0.0, 1.0),
                )
            };
            let dt = ctx.input(|i| i.stable_dt);
            let mouse = next.hover_pos().filter(|_| !next.dragged());
            if self.music.visual.show(
                &p,
                r,
                (look, self.cfg.colours),
                self.engine.as_ref(),
                (dt, mouse),
                ground,
            ) {
                ctx.request_repaint();
            }
            let values = self.music.visual.measured();
            if look.is_measure() && !values.is_empty() {
                let mut place = r;
                if large {
                    place.min.y = top.min.y + if beside { 0.0 } else { ROUND + 8.0 };
                }
                science::paint_text(&p, place, large && beside, look.name(), values);
            }
            let scale: &[(f32, &str)] = &[
                (50.0, "50"),
                (200.0, "200"),
                (1e3, "1k"),
                (5e3, "5k"),
                (15e3, "15k"),
            ];
            for &(hz, name) in scale.iter().filter(|_| Visual::has_scale(look)) {
                let x = (hz / PITCH.0).ln() / (PITCH.1 / PITCH.0).ln();
                p.text(
                    Pos2::new(egui::lerp(r.x_range(), x), r.bottom() + 4.0),
                    Align2::CENTER_TOP,
                    if hz == 15e3 { "15k Hz" } else { name },
                    FontId::proportional(12.0),
                    theme::MUTED,
                );
            }
        } else {
            self.music.visual.clear();
        }

        if large {
            let round = Rect::from_min_size(top.min, Vec2::splat(ROUND));
            match cover {
                Some(id) => {
                    // the middle of a cover that is not square
                    let part = Vec2::splat(shape.x.min(shape.y)) / shape;
                    let uv = Rect::from_center_size(Pos2::new(0.5, 0.5), part);
                    p.add(
                        epaint::RectShape::filled(round, ROUND / 2.0, Color32::WHITE)
                            .with_texture(id, uv),
                    );
                }
                None => {
                    p.circle_filled(round.center(), ROUND / 2.0, theme::DEEP);
                    theme::paint(&p, Icon::Note, round.center(), ROUND * 0.5, theme::ACCENT);
                }
            }
            let values = self.cfg.look.is_measure() && beside;
            let room = top.width() - ROUND - 14.0 - if values { 330.0 } else { 0.0 };
            let who = [t.artist.as_str(), t.album.as_str()];
            let who: Vec<&str> = who.into_iter().filter(|s| !s.is_empty()).collect();
            let who = who.join("  \u{b7}  ");
            let mut lines = vec![(title.as_str(), theme::strong(18.0), theme::TEXT)];
            if !who.is_empty() {
                lines.push((&who, FontId::proportional(14.0), theme::MUTED));
            }
            let lines = lines.into_iter().map(|(s, font, col)| {
                let mut job = egui::text::LayoutJob::simple(s.into(), font, col, room);
                job.wrap.max_rows = 1;
                p.layout_job(job)
            });
            let lines: Vec<_> = lines.collect();
            let high: f32 = lines.iter().map(|g| g.size().y).sum();
            let mut at = Pos2::new(round.right() + 14.0, round.center().y - high / 2.0);
            for g in lines {
                let h = g.size().y;
                p.galley(at, g, theme::TEXT);
                at.y += h;
            }
            return;
        }

        // cover and text side by side, or below each other if there is no room
        let wide = top.width() > top.height() * 1.35;
        let side = if wide {
            top.height().min(top.width() * 0.42).min(420.0)
        } else {
            (top.height() - if mini { 70.0 } else { 120.0 })
                .min(top.width())
                .min(420.0)
        };
        let gap = if mini { 14.0 } else { 32.0 };
        let room = if wide {
            (top.width() - side - gap).max(40.0)
        } else {
            top.width()
        };
        let line = |text: &str, font: FontId, col: Color32, rows: usize| {
            let mut job = egui::text::LayoutJob::simple(text.into(), font, col, room);
            job.wrap.max_rows = rows;
            if !wide {
                job.halign = egui::Align::Center;
            }
            p.layout_job(job)
        };
        let big = if mini { 17.0 } else { 28.0 };
        let mut lines = vec![line(&title, theme::strong(big), theme::TEXT, 2)];
        if let Some(e) = &self.failed {
            lines.push(line(
                "This song cannot be played",
                theme::strong(16.0),
                theme::DANGER,
                1,
            ));
            lines.push(line(e, FontId::proportional(14.0), theme::MUTED, 3));
        } else {
            for (s, size, col) in [
                (&t.artist, 0.62 * big, theme::TEXT),
                (&t.album, 0.54 * big, theme::MUTED),
            ] {
                if !s.is_empty() {
                    lines.push(line(s, FontId::proportional(size.max(13.0)), col, 1));
                }
            }
        }
        let space = if mini { 3.0 } else { 8.0 };
        let high: f32 = lines.iter().map(|g| g.size().y + space).sum::<f32>() - space;
        let long = lines.iter().map(|g| g.size().x).fold(0.0, f32::max);
        let covered = side >= 40.0;
        let (at, mut text) = if wide {
            let left = top.center().x - (side + gap + long) / 2.0;
            let c = Rect::from_min_size(
                Pos2::new(left, top.center().y - side / 2.0),
                Vec2::splat(side),
            );
            (c, Pos2::new(c.right() + gap, top.center().y - high / 2.0))
        } else {
            let all = high + if covered { side + gap * 0.6 } else { 0.0 };
            let y = top.center().y - all / 2.0;
            let c = Rect::from_min_size(
                Pos2::new(top.center().x - side.max(0.0) / 2.0, y),
                Vec2::splat(side.max(0.0)),
            );
            let below = if covered { c.bottom() + gap * 0.6 } else { y };
            (c, Pos2::new(top.center().x, below))
        };
        if covered {
            match cover {
                Some(id) => {
                    let k = side / shape.x.max(shape.y);
                    let r = Rect::from_center_size(at.center(), shape * k);
                    p.rect_filled(
                        r.translate(Vec2::new(0.0, 5.0)).expand(3.0),
                        12.0,
                        Color32::from_black_alpha(70),
                    );
                    p.add(
                        epaint::RectShape::filled(r, 10.0, Color32::WHITE)
                            .with_texture(id, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))),
                    );
                }
                None => {
                    p.rect_filled(at, 10.0, theme::DEEP);
                    theme::paint(&p, Icon::Note, at.center(), side * 0.5, theme::ACCENT);
                }
            }
        }
        for g in lines {
            let h = g.size().y;
            p.galley(text, g, theme::TEXT);
            text.y += h + space;
        }
    }
}
