//! The player window: input, picture, timeline and control bar.

use crate::analysis::Analysis;
use crate::music::Music;
use crate::palette::Mode as Shade;
use crate::platform::{self, Awake, MediaControls, Song};
use crate::stats::Stats;
use crate::theme::{self, icon_button, sized_button, slider, stage, Icon};
use crate::updater::{State as Update, Updater};
use crate::video::Renderer;
use crate::window_fit::{self, ScreenFit};
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2, ViewportCommand,
};
use pc_core::config::{keep_folder, remember, Config};
use pc_core::places::Places;
use pc_core::playlist::{self, file_name, Kind, Playlist, Repeat};
use pc_core::subtitles::{self, Cue};
use pc_core::time::{clock, clock_ms, slider_step};
use pc_core::view::{stored_point, View};
use pc_media::engine::{Engine, Info, Status};
use pc_media::reader::Frame;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Height of the buttons that lie over the picture in full screen.
pub const OVERLAY: f32 = 88.0;
/// Slowest and fastest speed of the slider.
const SPEED: (f64, f64) = (0.1, 4.0);
/// Speeds the slider sticks to.
const SPEED_STOPS: [f64; 7] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0];
const MIN_SIZE: Vec2 = Vec2::new(window_fit::LEAST_SIZE[0], window_fit::LEAST_SIZE[1]);
const MIN_MINI: Vec2 = Vec2::new(320.0, 180.0);
/// Widest the row of buttons gets; the timeline above uses the whole window.
const CONTROLS_WIDTH: f32 = 1000.0;
/// Way of the mouse for one picture when pulling with the wheel button.
const FINE_DRAG: f32 = 8.0;
/// Kept free for drawing before the display changes its picture.
const DRAW_TIME: Duration = Duration::from_millis(6);
/// Rest of the wheel after which a video that was running goes on.
const RESUME_AFTER: Duration = Duration::from_millis(300);
/// Way of one notch in a running video, in seconds. Short videos move less, by a
/// hundredth of their length.
const NOTCH: f64 = 2.0;
/// How often the place in a running video is kept.
const KEEP_EVERY: Duration = Duration::from_secs(10);
/// How long the way back to the start is offered.
const OFFER_START: Duration = Duration::from_secs(8);
const HIDE_AFTER: Duration = Duration::from_millis(2500);

pub enum Picked {
    Files(Vec<PathBuf>),
    Add(Vec<PathBuf>),
    Folders(Vec<PathBuf>),
    /// Only put into the list of folders.
    Keep(Kind, Vec<PathBuf>),
    Subtitle(PathBuf),
    /// Something was done; tell the user.
    Note(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Dialog {
    Equalizer,
    Properties,
    Shortcuts,
    Design,
    Update,
    About,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Normal,
    Full,
    Mini,
}

pub struct App {
    pub cfg: Config,
    cfg_path: PathBuf,
    saved: Config,
    pub list: Playlist,
    /// Go on with the next file by itself (a folder or several files were opened).
    auto_next: bool,
    pub engine: Option<Engine>,
    /// The next file, already opened so that switching is immediate.
    upcoming: Option<Engine>,
    pub info: Option<Info>,
    pub failed: Option<String>,
    /// Files in a row that could not be played and were skipped.
    skipped: usize,
    /// The user chose this file in the list, so its error stays in view.
    pub chosen: bool,
    pub frame: Option<Arc<Frame>>,
    pub analysis: Analysis,
    renderer: Renderer,
    pub view: View,
    pub turns: u8,
    pub speed: f64,
    pub list_open: bool,
    pub home: bool,
    pub mode: Mode,
    normal_size: Vec2,
    /// Keeps the window on the display.
    pub fit: Option<ScreenFit>,
    pub dialog: Option<Dialog>,
    pub cues: Vec<Cue>,
    pub subtitle_files: Vec<PathBuf>,
    pub subtitle: Option<PathBuf>,
    tx: Sender<Picked>,
    rx: Receiver<Picked>,
    pub updater: Updater,
    media: Option<MediaControls>,
    media_state: (Option<String>, Option<Song>, bool),
    awake: Awake,
    pub music: Music,
    /// The current file is a song: no picture, steps go by seconds.
    is_song: bool,
    /// Time between two pictures of the display, and when it was asked.
    period: Option<(Duration, Instant)>,
    hwnd: Option<isize>,
    /// A song is in view and its spectrum moves with every update.
    flowing: bool,
    /// Part of a picture left over from fine wheels, touchpads and pulling.
    fine: f32,
    /// The same for the wheel over a slider.
    fine_slider: f32,
    scrub_playing: Option<bool>,
    /// The mouse moves a running video finely: when it goes on.
    resume_at: Option<Instant>,
    /// When the place in the video was kept last.
    kept_at: Instant,
    /// The video went on here instead of at the start, and since when.
    went_on: Option<(f64, Instant)>,
    /// A single click plays or pauses only if no second click follows.
    click_at: Option<Instant>,
    /// A menu was open in the last update, so a click only closes it.
    menu_open: bool,
    active_at: Instant,
    note: Option<(String, Instant)>,
    stats: Stats,
    #[cfg(feature = "uitest")]
    script: Option<crate::uitest::Script>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>) -> App {
        theme::install(&cc.egui_ctx);
        let cfg_path = Config::default_path();
        let cfg = Config::load(&cfg_path);
        theme::choose(&cc.egui_ctx, Shade::from_id(&cfg.mode), &cfg.theme);
        let (tx, rx) = channel();
        let ctx = cc.egui_ctx.clone();
        let media =
            hwnd(cc).and_then(|h| MediaControls::new(h, move || ctx.request_repaint()).ok());
        let mut app = App {
            saved: cfg.clone(),
            cfg,
            cfg_path,
            list: Playlist::default(),
            auto_next: false,
            engine: None,
            upcoming: None,
            info: None,
            failed: None,
            skipped: 0,
            chosen: false,
            frame: None,
            analysis: Analysis::new(),
            renderer: Renderer::default(),
            view: View::default(),
            turns: 0,
            speed: 1.0,
            list_open: false,
            home: true,
            mode: Mode::Normal,
            normal_size: window_fit::SIZE.into(),
            fit: own_place().then(|| ScreenFit::new(cc)).flatten(),
            dialog: None,
            cues: Vec::new(),
            subtitle_files: Vec::new(),
            subtitle: None,
            tx,
            rx,
            updater: Updater::default(),
            media,
            media_state: (None, None, false),
            awake: Awake::No,
            music: Music::new(&cc.egui_ctx),
            is_song: false,
            period: None,
            hwnd: hwnd(cc),
            flowing: false,
            fine: 0.0,
            fine_slider: 0.0,
            scrub_playing: None,
            resume_at: None,
            kept_at: Instant::now(),
            went_on: None,
            click_at: None,
            menu_open: false,
            active_at: Instant::now(),
            note: None,
            stats: Stats::new(),
            #[cfg(feature = "uitest")]
            script: crate::uitest::Script::from_env(),
        };
        app.list.repeat = app.cfg.repeat;
        app.list.set_shuffle(app.cfg.shuffle, seed());
        if app.cfg.check_updates && !crate::wikihub::updates_us() {
            app.updater.check(&cc.egui_ctx, true);
        }
        app.sort_old_folders();
        app.open_paths(&cc.egui_ctx, files);
        app
    }

    pub fn note(&mut self, text: impl Into<String>) {
        self.note = Some((text.into(), Instant::now()));
    }

    fn save(&mut self) {
        self.cfg.merge_folders(&self.saved, &self.cfg_path);
        let _ = self.cfg.save(&self.cfg_path);
        self.saved = self.cfg.clone();
    }

    fn gains(&self) -> [f32; 10] {
        if self.cfg.equalizer_on {
            self.cfg.equalizer
        } else {
            [0.0; 10]
        }
    }

    pub fn apply_sound(&self) {
        if let Some(e) = &self.engine {
            e.set_volume(if self.cfg.muted { 0.0 } else { self.cfg.volume });
            e.set_equalizer(self.gains());
        }
    }

    // ---- folders ----

    /// Remembers a folder under music, videos or both, by what is in it.
    fn remember_folder(&mut self, dir: &Path, files: &[PathBuf]) {
        for kind in [Kind::Music, Kind::Video] {
            if files.iter().any(|f| Kind::of(f) == Some(kind)) {
                keep_folder(self.cfg.folders_mut(kind), dir);
            }
        }
    }

    /// Earlier versions had one list for everything.
    fn sort_old_folders(&mut self) {
        for d in std::mem::take(&mut self.cfg.recent_folders).iter().rev() {
            match playlist::media_in(d) {
                Ok(v) if !v.is_empty() => self.remember_folder(d, &v),
                // not reachable now, perhaps on another drive: do not lose it
                _ => keep_folder(&mut self.cfg.video_folders, d),
            }
        }
    }

    /// Adds folders to one of the lists, without touching what plays.
    fn add_to_list(&mut self, kind: Kind, dirs: &[PathBuf]) {
        let what = match kind {
            Kind::Music => "music",
            Kind::Video => "videos",
        };
        let mut added = 0;
        for d in dirs.iter().rev() {
            if files_of(d, kind).is_ok_and(|v| !v.is_empty()) {
                keep_folder(self.cfg.folders_mut(kind), d);
                added += 1;
            }
        }
        self.note(match (added, dirs.len()) {
            (0, 1) => format!("No {what} found in this folder"),
            (0, _) => format!("No {what} found in these folders"),
            (1, 1) => "Folder added".into(),
            (a, n) if a == n => format!("{n} folders added"),
            (a, n) => format!("{a} of {n} folders added, the others have no {what}"),
        });
    }

    /// Plays all files of one kind from these folders, one folder after the other.
    pub fn play_folders(&mut self, ctx: &egui::Context, kind: Kind, dirs: &[PathBuf]) {
        let mut files = Vec::new();
        let mut error = None;
        for d in dirs {
            match files_of(d, kind) {
                Ok(v) => files.extend(v),
                Err(e) => error = Some(e),
            }
        }
        match error {
            Some(e) if files.is_empty() => self.note(format!("Cannot read the folder: {e}")),
            _ => self.play_list(ctx, files),
        }
    }

    fn play_list(&mut self, ctx: &egui::Context, mut files: Vec<PathBuf>) {
        // a folder and one inside of it hold the same songs
        let mut seen = std::collections::HashSet::new();
        files.retain(|f| seen.insert(f.clone()));
        if files.is_empty() {
            return self.note("There are no videos or songs in this folder");
        }
        self.chosen = false;
        self.list.set(files, 0);
        self.auto_next = true;
        self.list_open = true;
        self.open_current(ctx, true);
    }

    // ---- opening ----

    fn load(&self, ctx: &egui::Context, path: &Path) -> Engine {
        let ctx = ctx.clone();
        Engine::open(path, self.cfg.hardware, move || ctx.request_repaint())
    }

    /// Opens files and folders from the command line, the dialogs or dropped ones.
    pub fn open_paths(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if let [one] = paths.as_slice() {
            if one.is_dir() {
                return self.open_folder(ctx, one);
            }
            if self.engine.is_some() && is_subtitle(one) {
                return self.load_subtitle(Some(one.clone()));
            }
            // one file: its folder is the list, so previous and next work
            let song = playlist::is_audio(one);
            let mut all = one
                .parent()
                .and_then(|d| playlist::media_in(d).ok())
                .unwrap_or_default();
            all.retain(|p| p.parent() == one.parent() && playlist::is_audio(p) == song);
            if !all.contains(one) {
                all = vec![one.clone()];
            }
            let at = all.iter().position(|p| p == one).unwrap_or(0);
            self.list.set(all, at);
            // a single video stops at its end, music goes on
            self.auto_next = song;
            return self.open_current(ctx, true);
        }
        // single files by name, whole folders after them, each in its own order
        let (dirs, mut files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_dir());
        files.retain(|p| playlist::is_media(p));
        files.sort_by(|a, b| playlist::natural_cmp(&file_name(a), &file_name(b)));
        let mut below = Vec::new();
        for d in dirs.iter().rev() {
            let v = playlist::media_in(d).unwrap_or_default();
            self.remember_folder(d, &v);
            below.push(v);
        }
        files.extend(below.into_iter().rev().flatten());
        if !files.is_empty() {
            self.play_list(ctx, files);
        }
    }

    pub fn open_folder(&mut self, ctx: &egui::Context, dir: &Path) {
        match playlist::media_in(dir) {
            Ok(v) => {
                self.remember_folder(dir, &v);
                self.play_list(ctx, v);
            }
            Err(e) => self.note(format!("Cannot read the folder: {e}")),
        }
    }

    fn add_files(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        let first = self.list.is_empty();
        self.list.add(files);
        self.auto_next = true;
        self.upcoming = None;
        if first {
            self.open_current(ctx, true);
        }
    }

    /// Puts the files of a folder behind the current playlist.
    pub fn add_folder(&mut self, ctx: &egui::Context, kind: Kind, dir: &Path) {
        match files_of(dir, kind) {
            Ok(v) if !v.is_empty() => {
                self.note(format!("{} files added", v.len()));
                self.add_files(ctx, v);
            }
            Ok(_) => self.note("There are no videos or songs in this folder"),
            Err(e) => self.note(format!("Cannot read the folder: {e}")),
        }
    }

    /// The remembered folder the current file comes from. Music can lie deeper.
    pub fn current_folder(&self, kind: Kind) -> Option<&Path> {
        let p = self.list.current()?;
        if Kind::of(p) != Some(kind) {
            return None;
        }
        let dirs = self.cfg.folders(kind).iter().map(PathBuf::as_path);
        dirs.filter(|d| p.starts_with(d))
            .max_by_key(|d| d.as_os_str().len())
    }

    pub fn is_song(&self) -> bool {
        self.is_song
    }

    pub fn open_current(&mut self, ctx: &egui::Context, play: bool) {
        let Some(path) = self.list.current().cloned() else {
            return;
        };
        self.keep_place();
        let e = match self.upcoming.take() {
            Some(e) if e.path == path => e,
            _ => self.load(ctx, &path),
        };
        let song = playlist::is_audio(&path);
        if song != self.is_song {
            // slow motion is meant for the video, not for the music after it
            self.speed = 1.0;
        }
        self.is_song = song;
        if song {
            self.frame = None;
        }
        e.set_speed(self.speed);
        self.went_on = None;
        if let Some(at) = self.places().get(&path).filter(|_| self.cfg.go_on && !song) {
            e.seek(at);
            self.went_on = Some((at, Instant::now()));
        }
        if play {
            e.play();
        }
        self.engine = Some(e);
        self.apply_sound();
        self.info = None;
        self.failed = None;
        self.home = false;
        self.view = View::default();
        self.turns = 0;
        self.scrub_playing = None;
        self.resume_at = None;
        self.subtitle_files = if song {
            Vec::new()
        } else {
            subtitles::sidecars(&path)
        };
        self.load_subtitle(self.subtitle_files.first().cloned());
        remember(&mut self.cfg.recent_files, &path);
        ctx.request_repaint();
    }

    fn places(&self) -> Places {
        Places::beside(&self.cfg_path)
    }

    /// Remembers where the video is, so that it can go on there another day.
    fn keep_place(&mut self) {
        self.kept_at = Instant::now();
        let (Some(e), Some(i)) = (&self.engine, &self.info) else {
            return;
        };
        if self.cfg.go_on && !self.is_song && self.failed.is_none() {
            let _ = self.places().put(&e.path, e.position(), i.duration);
        }
    }

    pub fn toggle_go_on(&mut self) {
        self.cfg.go_on = !self.cfg.go_on;
        if !self.cfg.go_on {
            self.places().forget_all();
            self.note("Kept places in videos are deleted");
        }
    }

    /// Says that the video went on where it was left, with a way to the start.
    fn offer_start(&mut self, ctx: &egui::Context) {
        let Some((at, since)) = self.went_on else {
            return;
        };
        let left = OFFER_START.saturating_sub(since.elapsed());
        if left.is_zero() || self.home || self.failed.is_some() {
            self.went_on = None;
            return;
        }
        ctx.request_repaint_after(left);
        egui::Area::new("went on".into())
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 14.0))
            .show(ctx, |ui| {
                let frame = egui::Frame::NONE
                    .fill(theme::bar())
                    .stroke(Stroke::new(1.0_f32, theme::line()))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(12, 8));
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("Goes on at {}", clock(at)));
                        ui.add_space(6.0);
                        let b = ui.button("From the start");
                        if b.on_hover_text("Also with the Home key").clicked() {
                            if let Some(e) = &self.engine {
                                e.seek(0.0);
                            }
                            self.went_on = None;
                        }
                    });
                });
            });
    }

    pub fn go(&mut self, ctx: &egui::Context, step: isize) {
        if self.list.go(step) {
            self.chosen = false;
            self.open_current(ctx, true);
        }
    }

    pub fn load_subtitle(&mut self, path: Option<PathBuf>) {
        self.cues = Vec::new();
        self.subtitle = None;
        if let Some(p) = path {
            match subtitles::load(&p) {
                Ok(c) if !c.is_empty() => {
                    self.cues = c;
                    if !self.subtitle_files.contains(&p) {
                        self.subtitle_files.push(p.clone());
                    }
                    self.subtitle = Some(p);
                }
                Ok(_) => self.note("This file has no subtitles PlayCraft can read"),
                Err(e) => self.note(format!("Cannot read the subtitles: {e}")),
            }
        }
    }

    /// File dialogs run in their own thread, so the video goes on.
    fn dialog(
        &self,
        ctx: &egui::Context,
        pick: impl FnOnce(rfd::FileDialog) -> Option<Picked> + Send + 'static,
    ) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let dir = self
            .list
            .current()
            .or(self.cfg.recent_files.first())
            .and_then(|p| p.parent().map(Path::to_path_buf));
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new();
            if let Some(dir) = dir.filter(|d| d.is_dir()) {
                d = d.set_directory(dir);
            }
            if let Some(p) = pick(d) {
                let _ = tx.send(p);
                ctx.request_repaint();
            }
        });
    }

    pub fn pick_files(&self, ctx: &egui::Context, add: bool) {
        self.dialog(ctx, move |d| {
            let all = [playlist::VIDEO_EXTENSIONS, playlist::AUDIO_EXTENSIONS].concat();
            let v = d
                .add_filter("Videos and music", &all)
                .add_filter("Videos", playlist::VIDEO_EXTENSIONS)
                .add_filter("Music", playlist::AUDIO_EXTENSIONS)
                .add_filter("All files", &["*"])
                .set_title(if add { "Add files" } else { "Open files" })
                .pick_files()?;
            Some(if add {
                Picked::Add(v)
            } else {
                Picked::Files(v)
            })
        });
    }

    pub fn pick_folder(&self, ctx: &egui::Context) {
        self.dialog(ctx, |d| {
            d.set_title("Play a folder")
                .pick_folders()
                .map(Picked::Folders)
        });
    }

    /// Asks for folders to put into the list, several at once.
    pub fn pick_to_keep(&self, ctx: &egui::Context, kind: Kind) {
        self.dialog(ctx, move |d| {
            d.set_title(match kind {
                Kind::Music => "Add music folders",
                Kind::Video => "Add video folders",
            })
            .pick_folders()
            .map(|v| Picked::Keep(kind, v))
        });
    }

    pub fn pick_subtitle(&self, ctx: &egui::Context) {
        self.dialog(ctx, |d| {
            d.add_filter("Subtitles", &["srt", "vtt"])
                .set_title("Choose a subtitle file")
                .pick_file()
                .map(Picked::Subtitle)
        });
    }

    pub fn save_table(&self, ctx: &egui::Context, name: String, text: String) {
        self.dialog(ctx, move |d| {
            let p = d
                .add_filter("Table", &["csv"])
                .set_title("Save the measured values")
                .set_file_name(name)
                .save_file()?;
            Some(Picked::Note(match std::fs::write(&p, text) {
                Ok(()) => format!("Saved: {}", file_name(&p)),
                Err(e) => format!("Cannot save the table: {e}"),
            }))
        });
    }

    // ---- actions ----

    fn toggle(&mut self) {
        // about to go on counts as playing, so this is the wish for a pause
        if self.resume_at.take().is_some() {
            return;
        }
        if let Some(e) = &self.engine {
            e.toggle();
        }
    }

    /// Playing, or only held for a moment while the mouse moves the video finely.
    fn is_playing(&self) -> bool {
        self.resume_at.is_some() || self.engine.as_ref().is_some_and(Engine::is_playing)
    }

    /// Stops a video for moving it finely. One that was running goes on soon after
    /// the last call, one that was paused stays paused.
    fn hold(&mut self) {
        if self.is_song || !self.is_playing() {
            return;
        }
        if let Some(e) = &self.engine {
            e.pause();
            self.resume_at = Some(Instant::now() + RESUME_AFTER);
        }
    }

    fn resume(&mut self, ctx: &egui::Context) {
        let Some(at) = self.resume_at else { return };
        let now = Instant::now();
        if now < at {
            return ctx.request_repaint_after(at - now);
        }
        self.resume_at = None;
        let length = self.info.as_ref().map_or(0.0, |i| i.duration);
        if let Some(e) = &self.engine {
            // moved to the very end: playing would start at the beginning again
            if length <= 0.0 || e.position() < length - 0.1 {
                e.play();
            }
        }
    }

    fn skip(&mut self, secs: f64) {
        if let Some(e) = &self.engine {
            e.seek(e.position() + secs);
        }
    }

    fn step(&mut self, n: i64) {
        if self.is_song {
            return self.skip(n as f64);
        }
        if let Some(e) = &self.engine {
            self.stats.step();
            e.step(n);
        }
    }

    pub fn set_speed(&mut self, v: f64) {
        self.speed = v.clamp(SPEED.0, SPEED.1);
        if let Some(e) = &self.engine {
            e.set_speed(self.speed);
        }
    }

    fn change_volume(&mut self, d: f32) {
        self.cfg.volume = (self.cfg.volume + d).clamp(0.0, 1.0);
        self.cfg.muted = false;
        self.apply_sound();
        self.note(format!("Volume {:.0} %", self.cfg.volume * 100.0));
    }

    pub fn cycle_repeat(&mut self) {
        self.list.repeat = self.list.repeat.cycle();
        self.cfg.repeat = self.list.repeat;
    }

    fn toggle_shuffle(&mut self) {
        self.cfg.shuffle = !self.cfg.shuffle;
        self.list.set_shuffle(self.cfg.shuffle, seed());
        self.upcoming = None;
    }

    pub fn go_home(&mut self, ctx: &egui::Context) {
        self.resume_at = None;
        self.keep_place();
        if let Some(e) = &self.engine {
            e.pause();
        }
        self.set_mode(ctx, Mode::Normal);
        self.home = true;
    }

    pub fn set_mode(&mut self, ctx: &egui::Context, mode: Mode) {
        if mode == self.mode {
            return;
        }
        if self.mode == Mode::Normal {
            self.normal_size = ctx.screen_rect().size();
        }
        let send = |c| ctx.send_viewport_cmd(c);
        if self.mode == Mode::Mini {
            send(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            send(ViewportCommand::Decorations(true));
            send(ViewportCommand::InnerSize(self.normal_size));
            // the mini player may have been at the edge of the display
            if let Some(f) = &self.fit {
                f.check_soon(ctx);
            }
        }
        let least = if mode == Mode::Mini {
            MIN_MINI
        } else {
            MIN_SIZE
        };
        send(ViewportCommand::MinInnerSize(least));
        send(ViewportCommand::Fullscreen(mode == Mode::Full));
        if mode == Mode::Mini {
            let other = if self.is_song {
                (1.0, 1.0)
            } else {
                (16.0, 9.0)
            };
            let (w, h) = self.picture_size().unwrap_or(other);
            let k = (420.0 / w).min(420.0 / h);
            send(ViewportCommand::Decorations(false));
            send(ViewportCommand::InnerSize(Vec2::new(
                (w * k).max(320.0),
                (h * k).max(180.0),
            )));
            send(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }
        self.mode = mode;
        self.view = View::default();
    }

    /// Size of the picture as shown at 100 %.
    pub fn picture_size(&self) -> Option<(f32, f32)> {
        let (w, h) = self.frame.as_ref()?.format.display_size();
        Some(if self.turns % 2 == 1 { (h, w) } else { (w, h) })
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let pressed: Vec<(Key, egui::Modifiers)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        for (k, m) in pressed {
            let playing_view = !self.home;
            match (m.command, m.shift, k) {
                (true, false, Key::O) => self.pick_files(ctx, false),
                (true, true, Key::O) => self.pick_folder(ctx),
                (true, _, Key::M) if playing_view => {
                    let to = if self.mode == Mode::Mini {
                        Mode::Normal
                    } else {
                        Mode::Mini
                    };
                    self.set_mode(ctx, to);
                }
                (true, _, Key::L) => self.list_open = !self.list_open,
                (true, _, Key::I) if playing_view => self.dialog = Some(Dialog::Properties),
                (true, _, Key::E) => self.dialog = Some(Dialog::Equalizer),
                (false, _, Key::F1) => self.dialog = Some(Dialog::Shortcuts),
                (false, _, Key::F12) => crate::panels::next_design(self, ctx),
                (false, _, Key::Escape) => {
                    if self.dialog.take().is_none() {
                        self.set_mode(ctx, Mode::Normal);
                    }
                }
                _ if !playing_view => {}
                (false, _, Key::Space | Key::K) => self.toggle(),
                (false, _, Key::ArrowLeft) => self.skip(-10.0),
                (false, _, Key::ArrowRight) => self.skip(30.0),
                (false, _, Key::Comma) => {
                    self.resume_at = None;
                    self.step(-1);
                }
                (false, _, Key::Period) => {
                    self.resume_at = None;
                    self.step(1);
                }
                (false, _, Key::Home) => {
                    if let Some(e) = &self.engine {
                        e.seek(0.0);
                    }
                }
                (false, _, Key::ArrowUp) => self.change_volume(0.05),
                (false, _, Key::ArrowDown) => self.change_volume(-0.05),
                (false, _, Key::M) => {
                    self.cfg.muted = !self.cfg.muted;
                    self.apply_sound();
                }
                (false, _, Key::PageDown | Key::N) => self.go(ctx, 1),
                (false, _, Key::PageUp | Key::P) => self.go(ctx, -1),
                (false, _, Key::F | Key::F11) => {
                    let to = if self.mode == Mode::Full {
                        Mode::Normal
                    } else {
                        Mode::Full
                    };
                    self.set_mode(ctx, to);
                }
                (false, _, Key::A) if playing_view => self.toggle_analysis(ctx),
                (false, true, Key::V) if playing_view && self.is_song => self.toggle_cover(),
                (_, _, Key::Num0) if self.is_song => self.reset_look(),
                (_, _, Key::Num0) => self.view = View::default(),
                (false, _, Key::Minus) => self.nudge_speed(-1),
                (false, _, Key::Plus | Key::Equals) => self.nudge_speed(1),
                (false, _, Key::Backspace) => self.set_speed(1.0),
                (false, _, Key::R) => {
                    self.turns = (self.turns + 1) % 4;
                    self.view = View::default();
                }
                _ => {}
            }
        }
    }

    /// Next slower or faster stop of the speed slider.
    fn nudge_speed(&mut self, dir: i32) {
        let mut stops = vec![SPEED.0];
        stops.extend(SPEED_STOPS);
        stops.push(SPEED.1);
        let v = if dir > 0 {
            stops.iter().find(|s| **s > self.speed + 1e-6)
        } else {
            stops.iter().rev().find(|s| **s < self.speed - 1e-6)
        };
        if let Some(v) = v {
            self.set_speed(*v);
            self.note(format!("Speed {}", speed_text(self.speed)));
        }
    }

    /// The wheel over the picture: zoom with Ctrl, otherwise it moves
    /// the time, see `fine_step`.
    fn wheel(&mut self, ctx: &egui::Context, area: Rect) {
        let Some(mouse) = ctx.pointer_latest_pos() else {
            return;
        };
        for (notches, ctrl) in wheel_notches(ctx) {
            if ctrl {
                if let Some(pic) = self.picture_size() {
                    let at = mouse - area.min;
                    let win = (area.width(), area.height());
                    self.view
                        .zoom_at(1.2f32.powf(notches), (at.x, at.y), win, pic);
                }
            } else {
                self.wheel_step(notches);
            }
        }
    }

    fn wheel_step(&mut self, notches: f32) {
        // towards you goes forward, like scrolling down a page
        let dir = if self.cfg.wheel_reversed { 1.0 } else { -1.0 };
        let length = self.info.as_ref().map_or(0.0, |i| i.duration);
        let running = (length / 100.0).clamp(0.5, NOTCH);
        self.fine_step(notches * dir, running);
    }

    /// A paused video moves by pictures and stays paused; parts of a picture add up.
    /// A running one moves by `running` seconds each and goes on. Music moves by
    /// seconds.
    fn fine_step(&mut self, pictures: f32, running: f64) {
        if pictures == 0.0 {
            return;
        }
        if !self.is_song && self.is_playing() {
            self.hold();
            self.fine = 0.0;
            return self.skip(f64::from(pictures) * running);
        }
        if self.fine.signum() != pictures.signum() {
            self.fine = 0.0;
        }
        self.fine += pictures;
        let whole = self.fine.trunc();
        self.fine -= whole;
        if whole != 0.0 {
            self.step(whole as i64);
        }
    }

    /// Pulling with the wheel button held: a second or, paused, a picture per `FINE_DRAG`.
    pub fn fine_drag(&mut self, resp: &egui::Response) {
        let middle = egui::PointerButton::Middle;
        if resp.drag_started_by(middle) {
            self.fine = 0.0;
        }
        if resp.dragged_by(middle) {
            self.hold();
            self.fine_step(resp.drag_delta().x / FINE_DRAG, 1.0);
            resp.ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
    }

    /// A click on the picture or cover plays or pauses, a double click changes to
    /// the full screen and back. Music only leaves it that way: someone who clicks
    /// around in the moving picture does not want a larger window.
    pub fn click(&mut self, ctx: &egui::Context, resp: &egui::Response) {
        if resp.double_clicked() {
            self.click_at = None;
            if !self.view.is_reset() {
                self.view = View::default();
            } else if self.mode != Mode::Normal {
                self.set_mode(ctx, Mode::Normal);
            } else if !self.is_song {
                self.set_mode(ctx, Mode::Full);
            }
        } else if resp.clicked() && !self.menu_open {
            self.click_at = Some(Instant::now());
        }
        if let Some(t) = self.click_at {
            let wait = Duration::from_millis(260);
            if t.elapsed() >= wait {
                self.click_at = None;
                self.toggle();
            } else {
                ctx.request_repaint_after(wait - t.elapsed());
            }
        }
    }

    /// The mouse over the cover: the wheel is the volume.
    pub fn song_mouse(&mut self, ctx: &egui::Context, resp: &egui::Response) {
        if resp.contains_pointer() && self.dialog.is_none() {
            // with Ctrl it zooms the looks in 3D
            for (notches, ctrl) in wheel_notches(ctx) {
                if !ctrl {
                    self.change_volume(notches * 0.05);
                }
            }
        }
        self.fine_drag(resp);
        if resp.drag_started_by(egui::PointerButton::Primary) && self.mode == Mode::Mini {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        self.click(ctx, resp);
    }

    // ---- drawing ----

    fn stage(&mut self, ui: &mut Ui) {
        if self.is_song {
            self.song(ui);
        } else {
            self.picture(ui);
        }
    }

    fn picture(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(area, 0.0, Color32::BLACK);
        let resp = ui.interact(area, ui.id().with("picture"), Sense::click_and_drag());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Video picture")
        });
        if resp.contains_pointer() && self.dialog.is_none() {
            self.wheel(&ctx, area);
        }
        self.fine_drag(&resp);
        let win = (area.width(), area.height());
        let zoomed = !self.view.is_reset();
        if let Some(pic) = self.picture_size() {
            self.view.clamp(win, pic);
            if resp.dragged_by(egui::PointerButton::Primary) && zoomed {
                let d = resp.drag_delta();
                self.view.pan(d.x, d.y, win, pic);
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if resp.drag_started_by(egui::PointerButton::Primary) && self.mode == Mode::Mini
            {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
        }
        self.click(&ctx, &resp);
        if let (Some(f), Some(pic)) = (self.frame.clone(), self.picture_size()) {
            let place = self.view.place(win, pic);
            self.analysis.pixel = resp.hover_pos().and_then(|m| {
                let at = (m.x - area.left(), m.y - area.top());
                let (u, v) = stored_point(place, at, f.format.turns + self.turns)?;
                let (w, h) = (f.format.width as usize, f.format.height as usize);
                let inside = |t: f32, n: usize| ((t * n as f32) as usize).min(n - 1);
                Some((inside(u, w), inside(v, h)))
            });
            self.renderer
                .paint(ui.painter(), area, f, self.turns, place);
            self.subtitles(ui, area, place);
        }
        if let Some(e) = &self.failed {
            let p = ui.painter();
            p.text(
                area.center() - Vec2::new(0.0, 14.0),
                Align2::CENTER_CENTER,
                "This video cannot be played",
                theme::strong(18.0),
                stage::text(),
            );
            let g = p.layout(
                e.clone(),
                FontId::proportional(14.0),
                stage::muted(),
                area.width() * 0.8,
            );
            p.galley(
                area.center() + Vec2::new(-g.size().x / 2.0, 8.0),
                g,
                stage::muted(),
            );
        }
        if zoomed {
            let label = format!("{:.0} %", self.view.zoom * 100.0);
            badge(
                ui.painter(),
                area.right_top() + Vec2::new(-14.0, 14.0),
                Align2::RIGHT_TOP,
                &label,
            );
        }
    }

    /// Short message at the top, on every page.
    fn toast(&mut self, ctx: &egui::Context) {
        self.offer_start(ctx);
        let Some((t, at)) = &self.note else { return };
        let left = Duration::from_millis(1800).saturating_sub(at.elapsed());
        if left.is_zero() {
            self.note = None;
            return;
        }
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "note".into()));
        let at = ctx.screen_rect().center_top() + Vec2::new(0.0, 14.0);
        badge(&p, at, Align2::CENTER_TOP, t);
        ctx.request_repaint_after(left);
    }

    fn subtitles(&self, ui: &Ui, area: Rect, place: pc_core::view::Area) {
        let Some(e) = &self.engine else { return };
        let Some(text) = subtitles::at(&self.cues, e.position()) else {
            return;
        };
        let size = (area.height() * 0.045).clamp(14.0, 60.0) * self.cfg.subtitle_size;
        let g = ui.painter().layout(
            text,
            FontId::proportional(size),
            Color32::WHITE,
            area.width() * 0.9,
        );
        // inside the picture, or at the window edge when zoomed in
        let bottom = (area.top() + place.1 + place.3).min(area.bottom()) - size * 0.7;
        let r = Rect::from_center_size(
            Pos2::new(area.center().x, bottom - g.size().y / 2.0),
            g.size() + Vec2::new(size, size * 0.4),
        );
        ui.painter()
            .rect_filled(r, 4.0, Color32::from_black_alpha(165));
        ui.painter()
            .galley(r.min + Vec2::new(size / 2.0, size * 0.2), g, Color32::WHITE);
    }

    fn timeline(&mut self, ui: &mut Ui) {
        let playing = self.is_playing();
        let Some(e) = &self.engine else { return };
        let duration = self.info.as_ref().map_or(0.0, |i| i.duration);
        let pos = e.position();
        let text = |ui: &mut Ui, t: String, w: f32| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                t,
                FontId::proportional(13.0),
                theme::text(),
            );
        };
        let small = self.mode == Mode::Mini;
        text(ui, clock_ms(pos), if small { 80.0 } else { 88.0 });
        let w = (ui.available_width() - 70.0).max(40.0);
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::slider(true, pos, "Position"));
        text(ui, clock(duration), 58.0);
        let track = r.shrink2(Vec2::new(8.0, 0.0));
        let share = |t: f64| {
            if duration > 0.0 {
                (t / duration).clamp(0.0, 1.0) as f32
            } else {
                0.0
            }
        };
        let x = egui::lerp(track.x_range(), share(pos));
        let y = r.center().y;
        let half = if resp.hovered() || resp.dragged() {
            3.0
        } else {
            2.0
        };
        let bar =
            |a: f32, b: f32| Rect::from_min_max(Pos2::new(a, y - half), Pos2::new(b, y + half));
        ui.painter()
            .rect_filled(bar(track.left(), track.right()), 2.0, theme::line());
        ui.painter()
            .rect_filled(bar(track.left(), x), 2.0, theme::accent());
        ui.painter()
            .circle_filled(Pos2::new(x, y), half + 4.0, theme::text());
        let at = |p: Pos2| ((p.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64 * duration;
        if let Some(p) = resp.hover_pos() {
            let t = clock(at(p));
            let g = ui
                .painter()
                .layout_no_wrap(t, FontId::proportional(13.0), theme::text());
            let b = Rect::from_center_size(
                Pos2::new(p.x, r.top() - 14.0),
                g.size() + Vec2::new(12.0, 6.0),
            );
            let top = ui
                .ctx()
                .layer_painter(egui::LayerId::new(egui::Order::Tooltip, resp.id));
            top.rect_filled(b, 4.0, theme::raised());
            top.galley(b.min + Vec2::new(6.0, 3.0), g, theme::text());
        }
        let left = egui::PointerButton::Primary;
        // while dragging the video stands still and follows the mouse
        if resp.drag_started_by(left) {
            self.scrub_playing = Some(playing);
            self.resume_at = None;
            e.pause();
        }
        if resp.dragged_by(left) || resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if resp.clicked() || resp.drag_delta() != Vec2::ZERO || resp.drag_started_by(left) {
                    e.seek(at(p));
                }
            }
        }
        if resp.drag_stopped_by(left) && self.scrub_playing.take() == Some(true) {
            e.play();
        }
        // paused by pictures, running by seconds
        if resp.contains_pointer() && self.dialog.is_none() {
            for (notches, _) in wheel_notches(ui.ctx()) {
                self.wheel_step(notches);
            }
        }
        self.fine_drag(&resp);
    }

    fn controls(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let playing = self.is_playing();
        let mini = self.mode == Mode::Mini;
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
        ui.horizontal(|ui| self.timeline(ui));
        let (row, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
        let part = |r: Rect, l: egui::Layout| egui::UiBuilder::new().max_rect(r).layout(l);
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        let rtl = egui::Layout::right_to_left(egui::Align::Center);

        // middle: transport
        // on wide windows the buttons stay together in the middle
        let row = Rect::from_center_size(
            row.center(),
            Vec2::new(row.width().min(CONTROLS_WIDTH), row.height()),
        );
        // too narrow for one row: speed and the other buttons go below
        let narrow = !mini && row.width() < 860.0;
        let low = if narrow {
            ui.allocate_exact_size(Vec2::new(row.width(), 40.0), Sense::hover())
                .0
        } else {
            row
        };
        let half = if mini { 84.0 } else { 160.0 };
        let mid = Rect::from_center_size(row.center(), Vec2::new(half * 2.0, row.height()));
        let mut ui_mid = ui.new_child(part(mid, ltr));
        let u = &mut ui_mid;
        u.spacing_mut().item_spacing.x = 6.0;
        if !mini && icon_button(u, Icon::Shuffle, "Shuffle", self.cfg.shuffle, true).clicked() {
            self.toggle_shuffle();
        }
        if !mini
            && icon_button(
                u,
                Icon::Previous,
                "Previous (Page Up)",
                false,
                self.list.has(-1),
            )
            .clicked()
        {
            self.go(&ctx, -1);
        }
        if icon_button(u, Icon::Back10, "Back 10 seconds (Left)", false, true).clicked() {
            self.skip(-10.0);
        }
        let (r, resp) = u.allocate_exact_size(Vec2::splat(46.0), Sense::click());
        let tip = if playing {
            "Pause (Space)"
        } else {
            "Play (Space)"
        };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
        let fill = if resp.hovered() {
            theme::accent().gamma_multiply(1.15)
        } else {
            theme::accent()
        };
        u.painter().rect_filled(r.shrink(1.0), 13.0, fill);
        theme::paint(
            u.painter(),
            if playing { Icon::Pause } else { Icon::Play },
            r.center(),
            24.0,
            theme::on_accent(),
        );
        if resp.on_hover_text(tip).clicked() {
            self.toggle();
        }
        if icon_button(
            u,
            Icon::Forward30,
            "Forward 30 seconds (Right)",
            false,
            true,
        )
        .clicked()
        {
            self.skip(30.0);
        }
        if !mini
            && icon_button(u, Icon::Next, "Next (Page Down)", false, self.list.has(1)).clicked()
        {
            self.go(&ctx, 1);
        }
        let (icon, tip) = match self.list.repeat {
            Repeat::Off => (Icon::Repeat, "Repeat: off"),
            Repeat::All => (Icon::Repeat, "Repeat: the whole list"),
            Repeat::One => (Icon::RepeatOne, "Repeat: this one"),
        };
        if !mini && icon_button(u, icon, tip, self.list.repeat != Repeat::Off, true).clicked() {
            self.cycle_repeat();
        }

        // right: sound, subtitles, list, window
        let split = low.left() + (low.width() * 0.42).max(205.0);
        let edge = if narrow { split } else { mid.right() + 8.0 };
        let right = Rect::from_min_max(Pos2::new(edge, low.top()), low.max);
        let mut ui_right = ui.new_child(part(right, rtl));
        let u = &mut ui_right;
        // the button "Design" stands beside "Start page"; without room there, in the menu
        let design = (if narrow { split } else { mid.left() - 8.0 }) - low.left() >= 267.0;
        let badge = matches!(self.updater.state(), Update::Available(_));
        if !mini {
            let more = icon_button(u, Icon::More, "More options", false, true);
            if badge {
                u.painter().circle_filled(
                    more.rect.right_top() + Vec2::new(-8.0, 9.0),
                    4.0,
                    theme::danger(),
                );
            }
            crate::panels::more_menu(self, u, &more, !design);
        }
        if !mini {
            let full = self.mode == Mode::Full;
            let (i, t) = if full {
                (Icon::Window, "Leave full screen (Esc)")
            } else {
                (Icon::Full, "Full screen (F)")
            };
            if icon_button(u, i, t, false, true).clicked() {
                self.set_mode(&ctx, if full { Mode::Normal } else { Mode::Full });
            }
        }
        let tip = if mini {
            "Leave mini player (Ctrl+M)"
        } else {
            "Mini player (Ctrl+M)"
        };
        if icon_button(u, Icon::Mini, tip, mini, true).clicked() {
            self.set_mode(&ctx, if mini { Mode::Normal } else { Mode::Mini });
        }
        if !mini {
            if icon_button(u, Icon::List, "Playlist (Ctrl+L)", self.list_open, true).clicked() {
                self.list_open = !self.list_open;
            }
            let on = self.analysis_shown();
            if icon_button(u, Icon::Chart, "Analysis (A)", on, true).clicked() {
                self.toggle_analysis(&ctx);
            }
            if self.is_song {
                let on = self.cfg.equalizer_on;
                if icon_button(u, Icon::Equalizer, "Equalizer (Ctrl+E)", on, true).clicked() {
                    self.dialog = match self.dialog {
                        Some(Dialog::Equalizer) => None,
                        _ => Some(Dialog::Equalizer),
                    };
                }
            } else {
                let s = icon_button(
                    u,
                    Icon::Subtitles,
                    "Subtitles and sound track",
                    self.subtitle.is_some(),
                    true,
                );
                crate::panels::subtitle_menu(self, u, &s);
            }
            if right.width() > 326.0 {
                let v = if self.cfg.muted { 0.0 } else { self.cfg.volume };
                let (resp, new) = slider(u, 92.0, v, &[], "Volume");
                if let Some(n) = new {
                    self.cfg.volume = n;
                    self.cfg.muted = false;
                    self.apply_sound();
                }
                if resp.contains_pointer() {
                    if let Some((steps, per_one)) = self.slider_wheel(&ctx) {
                        let new = slider_step(f64::from(v), steps, per_one) as f32;
                        self.cfg.volume = new.clamp(0.0, 1.0);
                        self.cfg.muted = false;
                        self.apply_sound();
                    }
                }
                resp.on_hover_text(format!("Volume {:.0} % (wheel)", v * 100.0));
            }
            let silent = self.cfg.muted || self.cfg.volume == 0.0;
            let i = if silent { Icon::Muted } else { Icon::Volume };
            if icon_button(
                u,
                i,
                if silent { "Sound on (M)" } else { "Mute (M)" },
                false,
                true,
            )
            .clicked()
            {
                self.cfg.muted = !self.cfg.muted;
                self.apply_sound();
            }
        }

        // left: start page and speed
        let edge = if narrow { split } else { mid.left() - 8.0 };
        let left = Rect::from_min_max(low.min, Pos2::new(edge, low.bottom()));
        if mini {
            return;
        }
        let mut ui_left = ui.new_child(part(left, ltr));
        let u = &mut ui_left;
        if icon_button(u, Icon::Home, "Start page", false, true).clicked() {
            self.go_home(&ctx);
        }
        if design {
            let b = u.add(egui::Button::new("Design").frame(false));
            crate::panels::design_menu(self, u, &b, egui::AboveOrBelow::Above);
        }
        let used = u.min_rect().right() - left.left();
        self.speed_slider(u, left.with_min_x(left.left() + used - 38.0));
    }

    /// Always visible: slow motion on the left, fast on the right, 1x marked.
    fn speed_slider(&mut self, ui: &mut Ui, room: Rect) {
        let (lo, hi) = (SPEED.0.ln(), SPEED.1.ln());
        let to_share = |v: f64| ((v.ln() - lo) / (hi - lo)) as f32;
        // no room for the word in a narrow window
        let named = room.width() >= 270.0;
        let rest = if named { 188.0 } else { 140.0 };
        let width = (room.width() - rest).clamp(60.0, 190.0);
        ui.add_space(6.0);
        let mut over = named && ui.label("Speed").contains_pointer();
        let (resp, new) = slider(ui, width, to_share(self.speed), &[to_share(1.0)], "Speed");
        if let Some(s) = new.filter(|_| !resp.double_clicked()) {
            let v = (lo + s as f64 * (hi - lo)).exp();
            let near = SPEED_STOPS
                .iter()
                .find(|p| (to_share(**p) - s).abs() * width < 5.0);
            self.set_speed(near.copied().unwrap_or((v * 100.0).round() / 100.0));
        }
        if resp.double_clicked() {
            self.set_speed(1.0);
        }
        over |= resp.contains_pointer();
        resp.on_hover_text("Playback speed: wheel 0.01, Shift + wheel 0.1, double-click 1.00x");
        let normal = (self.speed - 1.0).abs() < 1e-6;
        let b = egui::Button::new(
            egui::RichText::new(speed_text(self.speed)).color(if normal {
                theme::muted()
            } else {
                theme::accent()
            }),
        )
        .frame(false);
        let b = ui.add(b);
        over |= b.contains_pointer();
        if b.on_hover_text("Back to normal speed").clicked() {
            self.set_speed(1.0);
        }
        if over {
            if let Some((steps, per_one)) = self.slider_wheel(ui.ctx()) {
                self.set_speed(slider_step(self.speed, steps, per_one));
            }
        }
        let tip = "Everything back to normal: speed 1.00x, volume 80 %, equalizer off, \
                   no zoom, not rotated";
        if sized_button(ui, (Icon::Reset, 28.0), tip, false, !self.is_normal()).clicked() {
            self.reset_all();
        }
    }

    /// The wheel over a slider: how many steps, and how many of them make 1. Hundredths,
    /// with Shift tenths. Away from you is more; parts of a notch add up.
    fn slider_wheel(&mut self, ctx: &egui::Context) -> Option<(i32, f64)> {
        if self.dialog.is_some() {
            return None;
        }
        let mut shift = false;
        for (notches, keys) in wheel_turns(ctx) {
            if self.fine_slider * notches < 0.0 {
                self.fine_slider = 0.0;
            }
            self.fine_slider += notches;
            shift |= keys.shift;
        }
        let whole = self.fine_slider.trunc();
        self.fine_slider -= whole;
        (whole != 0.0).then_some((whole as i32, if shift { 10.0 } else { 100.0 }))
    }

    /// Whether `reset_all` would change nothing.
    fn is_normal(&self) -> bool {
        self.speed == 1.0
            && self.cfg.volume == Config::default().volume
            && !self.cfg.muted
            && !self.cfg.equalizer_on
            && self.view.is_reset()
            && self.turns == 0
            && (!self.is_song || self.look_is_reset())
    }

    /// Playback as at the first start. Lists, folders, the chosen look and the bands
    /// of the equalizer stay; that is only switched off.
    fn reset_all(&mut self) {
        self.set_speed(1.0);
        self.cfg.volume = Config::default().volume;
        self.cfg.muted = false;
        self.cfg.equalizer_on = false;
        self.apply_sound();
        self.view = View::default();
        self.turns = 0;
        self.reset_look();
        self.note("Everything back to normal");
    }

    // ---- once per update ----

    /// Graphics drivers can wait for the display by turning in circles, which costs
    /// a whole processor core. For music most of that time is slept away. Videos keep
    /// the exact way: measured, some of their pictures came one step late.
    fn rest(&mut self) {
        if !self.flowing {
            return;
        }
        if self.period.is_none_or(|p| p.1.elapsed().as_secs() >= 2) {
            let p = self.hwnd.and_then(platform::display_period);
            self.period = Some((p.unwrap_or_default(), Instant::now()));
        }
        if let Some((p, _)) = self.period {
            std::thread::sleep(p.saturating_sub(DRAW_TIME));
        }
    }

    /// Title of the window and the media display of Windows.
    fn announce(&mut self, ctx: &egui::Context, playing: bool) {
        let Some(path) = self.list.current().cloned() else {
            return;
        };
        let (mut title, mut song) = (file_name(&path), None);
        let mut name = title.clone();
        if self.is_song {
            title = self.music.title(&path);
            let t = self.music.tags(&path).cloned().unwrap_or_default();
            name = if t.artist.is_empty() {
                title.clone()
            } else {
                format!("{title} - {}", t.artist)
            };
            let cover = self.music.thumbnail.as_ref().filter(|c| c.0 == path);
            song = Some(Song {
                artist: t.artist,
                album: t.album,
                cover: cover.map(|c| c.1.clone()),
            });
        }
        let state = (Some(title), song, playing);
        if state != self.media_state {
            if let Some(m) = &self.media {
                m.update(state.0.as_deref(), state.1.as_ref(), playing);
            }
            ctx.send_viewport_cmd(ViewportCommand::Title(format!("{name} - PlayCraft")));
            self.media_state = state;
        }
    }

    fn background(&mut self, ctx: &egui::Context) {
        self.music.collect(ctx);
        while let Ok(p) = self.rx.try_recv() {
            match p {
                Picked::Files(v) => self.open_paths(ctx, v),
                Picked::Folders(v) => match v.as_slice() {
                    [one] => self.open_folder(ctx, one),
                    _ => self.open_paths(ctx, v),
                },
                Picked::Keep(kind, v) => self.add_to_list(kind, &v),
                Picked::Note(t) => self.note(t),
                Picked::Subtitle(s) => self.load_subtitle(Some(s)),
                Picked::Add(v) => self.add_files(ctx, v),
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.open_paths(ctx, dropped);
        }
        let mut keys = Vec::new();
        if let Some(m) = &self.media {
            while let Ok(k) = m.keys.try_recv() {
                keys.push(k);
            }
        }
        for k in keys {
            use windows::Media::SystemMediaTransportControlsButton as B;
            match (k, &self.engine) {
                (B::Play, Some(e)) => e.play(),
                (B::Pause, Some(e)) => {
                    self.resume_at = None;
                    e.pause();
                }
                (B::Next, _) => self.go(ctx, 1),
                (B::Previous, _) => self.go(ctx, -1),
                _ => {}
            }
        }
        if self.updater.take_quit() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        let Some(e) = &self.engine else { return };
        if self.info.is_none() && self.failed.is_none() {
            match e.status() {
                Status::Ready(i) => {
                    // an MP4 file without pictures is a song too
                    self.is_song = i.music;
                    self.info = Some(i);
                    self.skipped = 0;
                }
                Status::Failed(m) => {
                    self.failed = Some(m);
                    self.frame = None;
                    // a folder goes on after a broken file, but not round and round
                    let more = self.skipped + 1 < self.list.items().len();
                    if self.auto_next && !self.chosen && more && self.list.has(1) {
                        let name = self.list.current().map(|p| file_name(p));
                        self.skipped += 1;
                        self.go(ctx, 1);
                        self.note(format!(
                            "Skipped, cannot be played: {}",
                            name.unwrap_or_default()
                        ));
                        return;
                    }
                }
                Status::Loading => {}
            }
        } else if let Status::Failed(m) = e.status() {
            self.failed = Some(m);
        }
        if let Some(f) = e.frame() {
            self.frame = Some(f);
        }
        let playing = e.is_playing();
        if e.take_ended() {
            let alone = self.list.items().len() == 1 && self.list.repeat == Repeat::All;
            if self.list.repeat == Repeat::One || alone {
                e.play();
            } else if self.auto_next || self.list.repeat == Repeat::All {
                self.go(ctx, 1);
            }
        }
        // open the next file early, once the current one runs
        let next = self
            .list
            .peek(1)
            .filter(|p| Some(*p) != self.list.current())
            .cloned();
        if let Some(n) = next {
            let there = self.upcoming.as_ref().is_some_and(|u| u.path == n);
            if !there && self.info.is_some() && self.engine.as_ref().is_some_and(Engine::is_settled)
            {
                self.upcoming = Some(self.load(ctx, &n));
            }
        }
        let awake = match (playing, self.is_song) {
            (false, _) => Awake::No,
            (_, true) => Awake::Computer,
            _ => Awake::Display,
        };
        if awake != self.awake {
            self.awake = awake;
            platform::keep_awake(awake);
        }
        self.announce(ctx, playing);
    }
}

impl eframe::App for App {
    #[cfg(feature = "uitest")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(s) = &mut self.script {
            s.feed(ctx, raw);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.mode != Mode::Full {
            if let Some(f) = &mut self.fit {
                f.update(ctx);
            }
        }
        self.rest();
        let began = Instant::now();
        theme::follow(ctx, Shade::from_id(&self.cfg.mode), &self.cfg.theme);
        self.background(ctx);
        self.keys(ctx);
        self.resume(ctx);
        let playing = self.is_playing();
        if playing && self.kept_at.elapsed() >= KEEP_EVERY {
            self.keep_place();
        }
        let moved = ctx.input(|i| {
            i.pointer.delta() != Vec2::ZERO || i.pointer.any_down() || !i.events.is_empty()
        });
        if moved {
            self.active_at = began;
        }
        let bar = egui::Frame::NONE
            .fill(theme::bar())
            .inner_margin(egui::Margin::symmetric(12, 6));
        if self.home || self.engine.is_none() {
            crate::panels::home(self, ctx);
        } else if self.mode == Mode::Normal {
            egui::TopBottomPanel::bottom("controls")
                .frame(bar)
                .show_separator_line(false)
                .show(ctx, |ui| self.controls(ui));
            if self.analysis.open {
                self.analysis_panel(ctx);
            }
            if self.list_open {
                crate::panels::playlist(self, ctx);
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| self.stage(ui));
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| self.stage(ui));
            let idle = self.active_at.elapsed();
            let busy = ctx.is_using_pointer()
                || ctx.memory(|m| m.any_popup_open())
                || self.dialog.is_some();
            if idle < HIDE_AFTER || busy {
                let screen = ctx.screen_rect();
                egui::Area::new("overlay".into())
                    .fixed_pos(Pos2::new(screen.left(), screen.bottom() - OVERLAY))
                    .show(ctx, |ui| {
                        bar.fill(theme::bar().gamma_multiply(0.94)).show(ui, |ui| {
                            ui.set_width(screen.width() - 24.0);
                            self.controls(ui);
                        });
                    });
                ctx.request_repaint_after(
                    HIDE_AFTER
                        .saturating_sub(idle)
                        .max(Duration::from_millis(50)),
                );
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::None);
            }
        }
        crate::panels::dialogs(self, ctx);
        self.toast(ctx);
        self.menu_open = ctx.memory(|m| m.any_popup_open());
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "drop".into()));
            let r = ctx.screen_rect();
            p.rect_filled(r, 0.0, Color32::from_black_alpha(170));
            p.rect_stroke(
                r.shrink(16.0),
                10.0,
                Stroke::new(2.0_f32, stage::accent()),
                egui::StrokeKind::Inside,
            );
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Drop videos, music or a folder to play",
                theme::strong(20.0),
                stage::text(),
            );
        }
        let settled = self.engine.as_ref().is_none_or(Engine::is_settled);
        #[cfg(feature = "uitest")]
        self.report(ctx, settled);
        self.stats.update(
            playing,
            began,
            self.frame.as_ref().map_or(0, |f| f.time),
            settled,
        );
        // nobody sees a minimised window; ten looks a second are enough for the end
        // of a file and the media keys
        let hidden = ctx.input(|i| i.viewport().minimized == Some(true));
        let moving = !self.is_song || !self.home || self.dialog.is_some();
        self.flowing = !hidden && playing && moving && self.is_song;
        if !hidden && (!settled || playing && moving) {
            ctx.request_repaint();
        } else if playing || !settled {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        // folders at once, the rest when nothing moves
        let lists = |c: &Config| (c.music_folders.clone(), c.video_folders.clone());
        let folders = lists(&self.cfg) != lists(&self.saved);
        let calm = !playing && settled && !ctx.is_using_pointer();
        if folders || (calm && self.cfg != self.saved) {
            self.save();
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.keep_place();
        self.stats
            .write(self.engine.as_ref().map_or(0, Engine::dropped));
        if self.cfg != self.saved {
            self.save();
        }
    }
}

#[cfg(feature = "uitest")]
impl App {
    fn report(&mut self, ctx: &egui::Context, settled: bool) {
        let Some(mut s) = self.script.take() else {
            return;
        };
        s.save_shot(ctx);
        // stands in for the answer of the folder dialog
        if let Some((kind, dirs)) = s.keep.take() {
            let kind = if kind == "music" {
                Kind::Music
            } else {
                Kind::Video
            };
            let _ = self.tx.send(Picked::Keep(kind, dirs));
            ctx.request_repaint();
        }
        if let Some(p) = s.csv.take() {
            let r = self.table().map(|t| std::fs::write(&p, t.1));
            s.write(&format!("csv {r:?}"));
        }
        if settled {
            if let Some(label) = s.state.take() {
                let e = self.engine.as_ref();
                // test clips carry their picture number as blocks at the top
                let number = self.frame.as_ref().map(|f| {
                    let w = f.format.width as usize;
                    let row = f.format.height as usize / 12 * w;
                    (0..16)
                        .filter(|i| f.luma()[row + (2 * i + 1) * w / 32] > 128)
                        .map(|i| 1u32 << i)
                        .sum::<u32>()
                });
                s.write(&format!(
                    "{label}: file={} index={:?} playing={} pos={:.3} picture={number:?} zoom={:.2} centre={:.3},{:.3} speed={:.2} volume={:.2} muted={} mode={} list={} cues={} failed={:?} window={:?} song={} title={:?} length={:.1} {} {}",
                    self.list.current().map(|p| file_name(p)).unwrap_or_default(),
                    self.list.current_index(),
                    e.is_some_and(Engine::is_playing),
                    e.map_or(0.0, Engine::position),
                    self.view.zoom,
                    self.view.cx,
                    self.view.cy,
                    self.speed,
                    self.cfg.volume,
                    self.cfg.muted,
                    match self.mode {
                        Mode::Normal => "normal",
                        Mode::Full => "full",
                        Mode::Mini => "mini",
                    },
                    self.list_open,
                    self.cues.len(),
                    self.failed,
                    ctx.screen_rect().size(),
                    self.is_song,
                    self.media_state.0,
                    self.info.as_ref().map_or(0.0, |i| i.duration),
                    self.music.describe(),
                    self.analysis.describe(),
                ));
            }
        }
        self.script = Some(s);
    }
}

/// The files of one kind in a folder.
fn files_of(dir: &Path, kind: Kind) -> std::io::Result<Vec<PathBuf>> {
    let mut v = playlist::media_in(dir)?;
    v.retain(|p| Kind::of(p) == Some(kind));
    Ok(v)
}

/// Turns of the wheel in this update, in notches, and whether Ctrl was held.
fn wheel_notches(ctx: &egui::Context) -> Vec<(f32, bool)> {
    let turns = wheel_turns(ctx).into_iter();
    turns.map(|(n, m)| (n, m.ctrl)).collect()
}

/// Turns of the wheel in this update, in notches, and the keys held with them.
pub fn wheel_turns(ctx: &egui::Context) -> Vec<(f32, egui::Modifiers)> {
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                } => {
                    let notches = match unit {
                        egui::MouseWheelUnit::Line => delta.y,
                        egui::MouseWheelUnit::Point => delta.y / 50.0,
                        egui::MouseWheelUnit::Page => delta.y * 3.0,
                    };
                    Some((notches, *modifiers | i.modifiers))
                }
                _ => None,
            })
            .collect()
    })
}

fn badge(p: &egui::Painter, at: Pos2, align: Align2, text: &str) {
    let g = p.layout_no_wrap(text.into(), FontId::proportional(14.0), stage::text());
    let r = align.anchor_size(at, g.size() + Vec2::new(20.0, 10.0));
    p.rect_filled(r, 6.0, Color32::from_black_alpha(190));
    p.galley(r.min + Vec2::new(10.0, 5.0), g, stage::text());
}

pub fn speed_text(v: f64) -> String {
    format!("{v:.2}x")
}

pub fn is_subtitle(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("srt") || e.eq_ignore_ascii_case("vtt"))
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// False while a test script decides about size and place of the window.
fn own_place() -> bool {
    let given = |name| cfg!(feature = "uitest") && std::env::var_os(name).is_some();
    !given("PLAYCRAFT_SCRIPT") && !given("PLAYCRAFT_POS")
}

fn hwnd(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}
