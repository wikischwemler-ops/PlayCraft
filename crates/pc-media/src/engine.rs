//! Playback engine: one thread decodes pictures, one plays the sound.
//!
//! The UI only reads and sets a small shared state and never waits for a decoder.
//! Decoded pictures lie in a `window` without gaps around the shown picture.
//! Going back needs the pictures before it: a second decoder starts at the key
//! frame before the window and fills the gap, ahead of the user's scrolling.
//! Steps go from picture to picture by their real times, so videos with a
//! variable frame rate work too.

use crate::audio;
use crate::reader::{has_video, AudioReader, Frame, Sample, VideoReader, RATE, TICKS};
use anyhow::{Context, Result};
use pc_core::playlist::is_audio;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Memory for decoded pictures.
const CACHE_BYTES: usize = 480 << 20;

#[derive(Clone, Debug, Default)]
pub struct Info {
    /// Size on screen at 100 %.
    pub size: (f32, f32),
    pub duration: f64,
    pub fps: f64,
    pub codec: String,
    pub hardware: bool,
    pub ten_bit: bool,
    /// Only sound, no pictures.
    pub music: bool,
}

#[derive(Clone, Debug)]
pub enum Status {
    Loading,
    Ready(Info),
    Failed(String),
}

pub(crate) struct State {
    pub quit: bool,
    status: Option<Result<Info, String>>,
    pub playing: bool,
    /// Position in seconds when `at` was set, or while the clock stands.
    pub base: f64,
    /// Set while the clock runs. Playing without it means: waiting for data.
    pub at: Option<Instant>,
    pub speed: f64,
    /// Changes whenever the sound has to start anew.
    pub generation: u64,
    /// None until the sound thread knows whether it can play.
    pub sound: Option<bool>,
    pub sound_error: Option<String>,
    pub tracks: Vec<(u32, String)>,
    pub track: Option<u32>,
    pub gain: f32,
    pub equalizer: [f32; 10],
    ended: bool,
    /// False for music: there are no pictures to wait for.
    pictures: bool,

    seek: Option<i64>,
    window: VecDeque<Arc<Frame>>,
    /// Nothing comes after (before) the window.
    at_end: bool,
    at_start: bool,
    /// Time of the shown picture.
    cur: i64,
    shown: Option<Arc<Frame>>,
    /// Steps still to go because their pictures are not decoded yet.
    pending: i64,
    /// Last scroll direction: decides what is decoded ahead.
    dir: i32,
    pub dropped: u64,
}

impl State {
    pub fn position(&self) -> f64 {
        self.base + self.at.map_or(0.0, |t| t.elapsed().as_secs_f64()) * self.speed
    }

    /// Pictures are there, so clock and sound may start.
    pub fn ready(&self) -> bool {
        self.playing && self.seek.is_none() && !(self.pictures && self.window.is_empty())
    }

    /// Corrects the clock to the time that is really heard.
    pub fn sync(&mut self, heard: f64) {
        let diff = heard - self.position();
        self.base += if diff.abs() > 0.08 { diff } else { diff * 0.05 };
    }

    fn index_of(&self, time: i64) -> usize {
        self.window
            .partition_point(|f| f.time <= time)
            .saturating_sub(1)
    }

    fn covers(&self, t: i64) -> bool {
        match (self.window.front(), self.window.back()) {
            (Some(a), Some(b)) => (a.time <= t || self.at_start) && (t < b.time || self.at_end),
            _ => false,
        }
    }

    fn show(&mut self, i: usize) {
        if let Some(f) = self.window.get(i) {
            self.cur = f.time;
            self.shown = Some(f.clone());
        }
    }

    /// Goes as many of the wanted steps as pictures are there.
    fn apply_steps(&mut self) {
        if self.pending == 0 || self.seek.is_some() || self.window.is_empty() {
            return;
        }
        let i = self.index_of(self.cur) as i64;
        let last = self.window.len() as i64 - 1;
        let to = (i + self.pending).clamp(0, last);
        self.pending -= to - i;
        if (self.pending < 0 && self.at_start) || (self.pending > 0 && self.at_end) {
            self.pending = 0;
        }
        if to != i {
            self.show(to as usize);
            self.base = self.cur as f64 / TICKS;
        }
    }

    fn duration(&self) -> f64 {
        match &self.status {
            Some(Ok(i)) => i.duration,
            _ => 0.0,
        }
    }

    fn finish(&mut self, end: f64) {
        self.playing = false;
        self.ended = true;
        self.at = None;
        self.base = end;
        self.generation += 1;
    }

    /// The last sound of a song has been heard. That is its real end; the length
    /// in the file can be an estimate.
    pub fn sound_finished(&mut self, end: f64) {
        if self.pictures || !self.playing {
            return;
        }
        if let Some(Ok(i)) = &mut self.status {
            i.duration = end;
        }
        self.finish(end);
    }

    /// Picks the picture for the current time and notices the end.
    fn tick(&mut self) {
        if !self.pictures {
            // normally the sound says when it is over; without a device the clock
            let d = self.duration();
            let silent = self.sound == Some(false) && self.seek.is_none();
            if self.playing && silent && d > 0.0 && self.position() >= d {
                self.finish(d);
            }
            return;
        }
        if !self.playing || self.seek.is_some() || self.window.is_empty() {
            return;
        }
        let pos = self.position();
        self.show(self.index_of((pos * TICKS) as i64));
        if self.at_end {
            let end = self.window.back().map_or(0.0, |f| f.end() as f64 / TICKS);
            if pos >= end.max(self.duration()) - 0.005 {
                self.finish(end.max(self.duration()));
            }
        }
    }
}

/// Seconds of heard sound that are kept.
pub const HISTORY: f32 = 4.0;

/// The sound of the last seconds, for the spectrum and the measurements.
pub(crate) struct Scope {
    /// Another one for each opened file.
    id: u64,
    /// Left and right, before the volume. The last pair is number `written`.
    recent: VecDeque<[f32; 2]>,
    written: u64,
    /// Number of the first pair since the sound was started last.
    start: u64,
    /// Samples heard so far, and when that was asked.
    heard: Option<(u64, Instant)>,
    /// End of the last answer; the clock of the sound may step back a little.
    last: u64,
}

impl Default for Scope {
    fn default() -> Scope {
        static ID: AtomicU64 = AtomicU64::new(1);
        Scope {
            id: ID.fetch_add(1, Ordering::Relaxed),
            recent: VecDeque::new(),
            written: 0,
            start: 0,
            heard: None,
            last: 0,
        }
    }
}

impl Scope {
    /// The sound starts anew somewhere. What was heard stays, the rest is dropped.
    pub fn restart(&mut self) {
        let end = self.end(false);
        self.recent.truncate(
            self.recent
                .len()
                .saturating_sub((self.written - end) as usize),
        );
        self.written = end;
        self.start = end;
        self.last = end;
        self.heard = None;
    }
    /// Number of the pair heard right now.
    fn end(&self, playing: bool) -> u64 {
        let now = self.heard.map_or(0, |(at, when)| {
            let since = when.elapsed().as_secs_f64().min(0.1);
            at + if playing {
                (since * RATE as f64) as u64
            } else {
                0
            }
        });
        now.max(self.last).min(self.written)
    }
    pub fn push(&mut self, v: [f32; 2]) {
        self.recent.push_back(v);
        self.written += 1;
        if self.recent.len() > (RATE as f32 * HISTORY) as usize {
            self.recent.pop_front();
        }
    }
    pub fn heard(&mut self, n: u64) {
        self.heard = Some((self.start + n, Instant::now()));
    }
}

pub(crate) struct Shared {
    state: Mutex<State>,
    scope: Mutex<Scope>,
    signal: Condvar,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn scope(&self) -> MutexGuard<'_, Scope> {
        self.scope.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Tells the UI that there is something new.
    pub fn wake(&self) {
        (self.wake)();
    }
    pub fn notify(&self) {
        self.signal.notify_all();
    }
    /// Sleeps until something changes, at most `ms`.
    pub fn wait(&self, ms: u64) {
        let g = self.lock();
        let _ = self.signal.wait_timeout(g, Duration::from_millis(ms));
    }
}

/// An opened video. Opening returns at once; see [`Engine::status`].
pub struct Engine {
    pub path: PathBuf,
    shared: Arc<Shared>,
}

impl Engine {
    /// `wake` is called from other threads when there is something new to show.
    pub fn open(path: &Path, hardware: bool, wake: impl Fn() + Send + Sync + 'static) -> Engine {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                quit: false,
                status: None,
                playing: false,
                base: 0.0,
                at: None,
                speed: 1.0,
                generation: 0,
                sound: None,
                sound_error: None,
                tracks: Vec::new(),
                track: None,
                gain: 1.0,
                equalizer: [0.0; 10],
                ended: false,
                pictures: true,
                seek: Some(0),
                window: VecDeque::new(),
                at_end: false,
                at_start: false,
                cur: 0,
                shown: None,
                pending: 0,
                dir: 0,
                dropped: 0,
            }),
            scope: Mutex::default(),
            signal: Condvar::new(),
            wake: Box::new(wake),
        });
        let (p, s) = (path.to_path_buf(), shared.clone());
        std::thread::spawn(move || {
            if let Err(e) = Worker::run(&p, hardware, &s) {
                let mut g = s.lock();
                g.playing = false;
                g.at = None;
                g.status = Some(Err(format!("{e:#}")));
                drop(g);
                (s.wake)();
            }
        });
        let (p, s) = (path.to_path_buf(), shared.clone());
        std::thread::spawn(move || audio::run(&p, &s));
        Engine {
            path: path.to_path_buf(),
            shared,
        }
    }

    /// Ends the video and waits for its threads, at most `wait`. Needed at the end
    /// of a program: Windows can hang when it unloads the video driver under them.
    pub fn close(self, wait: Duration) {
        let shared = self.shared.clone();
        drop(self);
        let t = Instant::now();
        while Arc::strong_count(&shared) > 1 && t.elapsed() < wait {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn change<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let r = f(&mut self.shared.lock());
        self.shared.notify();
        r
    }

    pub fn status(&self) -> Status {
        match &self.shared.lock().status {
            None => Status::Loading,
            Some(Ok(i)) => Status::Ready(i.clone()),
            Some(Err(e)) => Status::Failed(e.clone()),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.shared.lock().playing
    }

    /// True once after the video played to its end.
    pub fn take_ended(&self) -> bool {
        std::mem::take(&mut self.shared.lock().ended)
    }

    pub fn position(&self) -> f64 {
        let s = self.shared.lock();
        let d = s.duration();
        let p = s.position().max(0.0);
        if d > 0.0 {
            p.min(d)
        } else {
            p
        }
    }

    /// The picture to show now.
    pub fn frame(&self) -> Option<Arc<Frame>> {
        let mut s = self.shared.lock();
        s.tick();
        s.shown.clone()
    }

    /// The picture before the shown one, if it is still there.
    pub fn frame_before(&self) -> Option<Arc<Frame>> {
        let s = self.shared.lock();
        let i = s.index_of(s.shown.as_ref()?.time);
        s.window.get(i.checked_sub(1)?).cloned()
    }

    /// Starts playing; from the beginning if the video is at its end.
    pub fn play(&self) {
        self.change(|s| {
            if s.playing {
                return;
            }
            let end = s.window.back().map_or(0.0, |f| f.end() as f64 / TICKS);
            let last = s.at_end && s.window.back().is_some_and(|f| f.time == s.cur);
            let total = s.duration().max(end);
            if s.seek.is_none() && (total > 0.0 && s.position() >= total - 0.01 || last) {
                s.base = 0.0;
                s.seek = s.pictures.then_some(0);
            }
            s.ended = false;
            s.pending = 0;
            s.dir = 0;
            s.playing = true;
            s.at = None;
            s.generation += 1;
        });
    }

    pub fn pause(&self) {
        self.change(|s| {
            if !s.playing {
                return;
            }
            s.tick();
            if !s.playing {
                return;
            }
            let heard = s.position();
            s.playing = false;
            s.at = None;
            s.generation += 1;
            if s.seek.is_none() {
                s.base = if s.pictures {
                    s.cur as f64 / TICKS
                } else {
                    heard
                };
            }
        });
    }

    pub fn toggle(&self) {
        if self.is_playing() {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Jumps to `t` seconds and keeps playing if it was playing.
    pub fn seek(&self, t: f64) {
        self.change(|s| {
            let d = s.duration();
            let t = t.clamp(0.0, if d > 0.0 { d } else { f64::MAX });
            let ticks = (t * TICKS) as i64;
            s.base = t;
            s.at = None;
            s.generation += 1;
            s.pending = 0;
            s.dir = 0;
            s.ended = false;
            if !s.pictures && s.status.is_some() {
                s.seek = None;
            } else if s.seek.is_none() && s.covers(ticks) {
                s.show(s.index_of(ticks));
            } else {
                s.seek = Some(ticks);
            }
        });
    }

    /// Pauses and goes `n` pictures forward or (negative) back. Music has none.
    pub fn step(&self, n: i64) {
        if !self.shared.lock().pictures {
            return;
        }
        self.pause();
        self.change(|s| {
            // turning around drops steps that are still open
            if s.pending.signum() == -n.signum() {
                s.pending = 0;
            }
            s.ended = false;
            s.dir = n.signum() as i32;
            s.pending += n;
            s.apply_steps();
        });
    }

    pub fn set_speed(&self, v: f64) {
        self.change(|s| {
            if s.speed != v {
                s.base = s.position();
                s.at = None;
                s.speed = v;
                s.generation += 1;
            }
        });
    }

    /// Loudness from 0 to 1.
    pub fn set_volume(&self, v: f32) {
        // squared: equal slider steps sound about equally large
        self.shared.lock().gain = v * v;
    }

    pub fn set_equalizer(&self, gains: [f32; 10]) {
        self.shared.lock().equalizer = gains;
    }

    /// Like `heard_both`, left and right mixed.
    pub fn heard(&self, n: usize) -> Vec<f32> {
        let s = self.heard_both(n);
        s.iter().map(|[l, r]| (l + r) / 2.0).collect()
    }

    /// The `n` pairs of samples that lead to the sound heard right now, after the
    /// equalizer and before the volume. Empty while nothing plays.
    pub fn heard_both(&self, n: usize) -> Vec<[f32; 2]> {
        if !self.is_playing() {
            return Vec::new();
        }
        let s = self.shared.scope();
        let Some((at, when)) = s.heard else {
            return Vec::new();
        };
        let now = at + (when.elapsed().as_secs_f64().min(0.1) * RATE as f64) as u64;
        let ahead = s.written.saturating_sub(now) as usize;
        let end = s.recent.len().saturating_sub(ahead);
        s.recent
            .range(end.saturating_sub(n)..end)
            .copied()
            .collect()
    }

    /// The last `n` pairs of samples that were heard, also while paused: number of the
    /// file, number of the last pair, the pairs. The numbers go on after a pause and
    /// after a jump, so the history shows what was really heard. At most `HISTORY`
    /// seconds.
    pub fn history(&self, n: usize) -> (u64, u64, Vec<[f32; 2]>) {
        let playing = self.is_playing();
        let mut s = self.shared.scope();
        let end = s.end(playing);
        s.last = end;
        let stop = s.recent.len().saturating_sub((s.written - end) as usize);
        let part = s.recent.range(stop.saturating_sub(n)..stop);
        (s.id, end, part.copied().collect())
    }

    pub fn tracks(&self) -> (Vec<(u32, String)>, Option<u32>) {
        let s = self.shared.lock();
        (s.tracks.clone(), s.track)
    }

    pub fn set_track(&self, id: u32) {
        self.change(|s| {
            s.track = Some(id);
            s.base = s.position();
            s.at = None;
            s.generation += 1;
        });
    }

    pub fn sound_error(&self) -> Option<String> {
        self.shared.lock().sound_error.clone()
    }

    /// Nothing is waiting: no jump, no steps.
    pub fn is_settled(&self) -> bool {
        let s = self.shared.lock();
        matches!(s.status, Some(Err(_))) || s.status.is_some() && s.seek.is_none() && s.pending == 0
    }

    /// Pictures left out because decoding was too slow.
    pub fn dropped(&self) -> u64 {
        self.shared.lock().dropped
    }

    /// Internal state as text, for tests and bug reports.
    pub fn describe(&self) -> String {
        let s = self.shared.lock();
        format!(
            "status {:?} seek {:?} pending {} cur {} window {:?}..{:?} ({}) start {} end {} playing {}",
            s.status,
            s.seek,
            s.pending,
            s.cur,
            s.window.front().map(|f| f.time),
            s.window.back().map(|f| f.time),
            s.window.len(),
            s.at_start,
            s.at_end,
            s.playing
        )
    }

    /// Decoded pictures before and after the shown one.
    pub fn cached(&self) -> (usize, usize) {
        let s = self.shared.lock();
        let i = s.index_of(s.cur);
        (i, s.window.len().saturating_sub(i + 1))
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // the threads end by themselves; waiting would block the UI
        self.change(|s| {
            s.quit = true;
            s.playing = false;
        });
    }
}

/// Fills the gap before the window.
struct Back {
    /// First picture of the window: the job ends there.
    until: i64,
    first: Option<Sample>,
    staged: VecDeque<Arc<Frame>>,
    limit: usize,
}

enum Job {
    Seek(i64),
    Forward,
    Back,
}

struct Worker<'a> {
    shared: &'a Shared,
    path: &'a Path,
    fwd: VideoReader,
    /// The forward decoder stands right behind the window.
    in_place: bool,
    bwd: Option<VideoReader>,
    back: Option<Back>,
    cap: usize,
    hardware: bool,
}

/// Seeks so that decoding starts at or before `t`. Some containers land too
/// late; then an earlier place is tried.
fn start_before(v: &mut VideoReader, t: i64) -> Result<Option<Sample>> {
    let mut from = t;
    for back in [0.0, 2.0, 10.0, f64::MAX] {
        from = (from as f64 - back * TICKS).max(0.0) as i64;
        v.seek(from)?;
        if let Some(s) = v.next_sample()? {
            if s.time <= t || from == 0 {
                return Ok(Some(s));
            }
        } else if from == 0 {
            break;
        }
    }
    Ok(None)
}

/// A song: only the clock is watched here, the sound thread does the rest.
fn music(path: &Path, shared: &Shared) -> Result<()> {
    let info = {
        // a file that gives no sound at all must count as broken
        let r = AudioReader::open_first(path)?;
        r.next()?.context("this file has no sound")?;
        Info {
            duration: r.duration as f64 / TICKS,
            codec: r.codec.clone(),
            music: true,
            ..Info::default()
        }
    };
    let mut s = shared.lock();
    s.pictures = false;
    s.pending = 0;
    s.status = Some(Ok(info));
    if let Some(t) = s.seek.take() {
        s.base = t as f64 / TICKS;
    }
    drop(s);
    shared.notify();
    shared.wake();
    loop {
        let mut s = shared.lock();
        if s.quit {
            return Ok(());
        }
        if s.at.is_none() && s.ready() && s.sound == Some(false) {
            s.at = Some(Instant::now());
        }
        s.tick();
        let ended = s.ended;
        drop(s);
        if ended {
            shared.wake();
        }
        shared.wait(50);
    }
}

impl Worker<'_> {
    fn run(path: &Path, hardware: bool, shared: &Shared) -> Result<()> {
        if is_audio(path) {
            return music(path, shared);
        }
        let fwd = match VideoReader::open(path, hardware) {
            Ok(v) => v,
            // only a file without any video is music; a missing codec is an error
            Err(_) if !has_video(path).unwrap_or(true) => return music(path, shared),
            Err(e) => return Err(e),
        };
        let f = fwd.format();
        let cap = (CACHE_BYTES / f.frame_bytes().max(1)).clamp(16, 300);
        let info = Info {
            size: f.display_size(),
            duration: fwd.duration as f64 / TICKS,
            fps: f.fps,
            codec: fwd.codec.clone(),
            hardware: fwd.is_hardware(),
            ten_bit: f.ten_bit,
            music: false,
        };
        shared.lock().status = Some(Ok(info));
        shared.notify();
        (shared.wake)();
        let mut w = Worker {
            shared,
            path,
            fwd,
            in_place: false,
            bwd: None,
            back: None,
            cap,
            hardware,
        };
        loop {
            let job = {
                let mut s = shared.lock();
                if s.quit {
                    return Ok(());
                }
                s.tick();
                if s.at.is_none() && s.ready() && s.sound == Some(false) {
                    s.at = Some(Instant::now());
                }
                let before = s.cur;
                s.apply_steps();
                if s.cur != before {
                    (shared.wake)();
                }
                w.choose(&s)
            };
            match job {
                None => shared.wait(if shared.lock().playing { 4 } else { 50 }),
                Some(Job::Seek(t)) => w.seek(t)?,
                Some(Job::Forward) => w.forward()?,
                Some(Job::Back) => w.backward()?,
            }
        }
    }

    fn choose(&self, s: &State) -> Option<Job> {
        if let Some(t) = s.seek {
            return Some(Job::Seek(t));
        }
        if s.window.is_empty() {
            return None;
        }
        let behind = s.index_of(if s.playing {
            (s.position() * TICKS) as i64
        } else {
            s.cur
        });
        let ahead = s.window.len() - 1 - behind;
        let few = 12.min(self.cap / 2);
        if s.playing {
            return (ahead < few && !s.at_end).then_some(Job::Forward);
        }
        if s.pending > 0 && !s.at_end {
            return Some(Job::Forward);
        }
        if s.pending < 0 && !s.at_start {
            return Some(Job::Back);
        }
        let (want_ahead, want_behind) = match s.dir {
            0 => (4, 8),
            1 => (few, 2),
            _ => (2, self.cap / 2),
        };
        if s.dir < 0 && behind < want_behind && !s.at_start {
            return Some(Job::Back);
        }
        if ahead < want_ahead && !s.at_end {
            return Some(Job::Forward);
        }
        (behind < want_behind && !s.at_start).then_some(Job::Back)
    }

    /// A newer jump or the end of the program makes the current one pointless.
    fn outdated(&self, t: i64) -> bool {
        let s = self.shared.lock();
        s.quit || s.seek != Some(t)
    }

    fn seek(&mut self, t: i64) -> Result<()> {
        self.back = None;
        self.in_place = false;
        let mut got: VecDeque<Arc<Frame>> = VecDeque::new();
        let mut next = start_before(&mut self.fwd, t)?;
        let mut last: Option<Sample> = None;
        let mut end = true;
        // pictures shortly before the target are kept: going back is likely
        let keep_from = t - (0.2 * TICKS) as i64;
        while let Some(s) = next {
            if self.outdated(t) {
                // show what is there, so dragging the timeline looks alive
                let f = Arc::new(self.fwd.copy(&s)?);
                let mut g = self.shared.lock();
                g.shown = Some(f);
                drop(g);
                (self.shared.wake)();
                return Ok(());
            }
            // only the next picture proves that the one before covers `t`:
            // some files report wrong picture lengths
            let done = s.time > t;
            if done || s.time >= keep_from {
                if done && got.is_empty() {
                    // a long gap before the target: the picture before it counts
                    if let Some(l) = last.take() {
                        got.push_back(Arc::new(self.fwd.copy(&l)?));
                    }
                }
                got.push_back(Arc::new(self.fwd.copy(&s)?));
                last = None;
            } else {
                last = Some(s);
            }
            if got.len() > self.cap / 2 {
                got.pop_front();
            }
            if done {
                end = false;
                break;
            }
            next = self.fwd.next_sample()?;
        }
        if let Some(l) = last {
            got.push_back(Arc::new(self.fwd.copy(&l)?));
        }
        let mut s = self.shared.lock();
        if s.seek != Some(t) {
            return Ok(());
        }
        if got.is_empty() {
            anyhow::bail!("no picture could be decoded");
        }
        s.seek = None;
        s.window = got;
        s.at_start = false;
        s.at_end = end;
        self.in_place = !end;
        let i = s.index_of(t);
        s.show(i);
        drop(s);
        self.shared.notify();
        (self.shared.wake)();
        Ok(())
    }

    fn forward(&mut self) -> Result<()> {
        let (last, late) = {
            let s = self.shared.lock();
            let last = s.window.back().map_or(0, |f| f.time);
            let late = (s.playing && s.at.is_some()).then(|| ((s.position() - 0.1) * TICKS) as i64);
            (last, late)
        };
        let mut next = if self.in_place {
            self.fwd.next_sample()?
        } else {
            self.in_place = true;
            start_before(&mut self.fwd, last)?
        };
        while next.as_ref().is_some_and(|s| s.time <= last) {
            if self.shared.lock().seek.is_some() {
                self.in_place = false;
                return Ok(());
            }
            next = self.fwd.next_sample()?;
        }
        let Some(sample) = next else {
            self.shared.lock().at_end = true;
            return Ok(());
        };
        if late.is_some_and(|l| sample.time + sample.duration < l) {
            // too slow: skip copying. The window must stay without gaps, so it
            // starts again at the next picture that is in time.
            let mut dropped = 1;
            let mut n = Some(sample);
            while let Some(s) = n {
                let pos = {
                    let g = self.shared.lock();
                    if g.seek.is_some() || g.quit {
                        self.in_place = false;
                        return Ok(());
                    }
                    (g.position() * TICKS) as i64
                };
                if s.time + s.duration >= pos || dropped > 60 {
                    let f = Arc::new(self.fwd.copy(&s)?);
                    let mut g = self.shared.lock();
                    g.window.clear();
                    g.window.push_back(f);
                    g.at_start = false;
                    g.dropped += dropped;
                    return Ok(());
                }
                dropped += 1;
                n = self.fwd.next_sample()?;
            }
            self.in_place = false;
            return Ok(());
        }
        let f = Arc::new(self.fwd.copy(&sample)?);
        let mut s = self.shared.lock();
        s.window.push_back(f);
        while s.window.len() > self.cap && s.index_of(s.cur) > self.cap / 4 {
            s.window.pop_front();
            s.at_start = false;
        }
        Ok(())
    }

    /// One picture of the backward job, so jumps are never blocked for long.
    fn backward(&mut self) -> Result<()> {
        if self.bwd.is_none() {
            self.bwd = Some(VideoReader::open(self.path, self.hardware)?);
        }
        let Some(v) = self.bwd.as_mut() else {
            return Ok(());
        };
        let (front, behind, ahead) = {
            let s = self.shared.lock();
            let i = s.index_of(s.cur);
            (
                s.window.front().map_or(0, |f| f.time),
                i,
                s.window.len() - 1 - i,
            )
        };
        if self.back.as_ref().map(|b| b.until) != Some(front) {
            let first = start_before(v, front - 1)?;
            if first.as_ref().is_none_or(|s| s.time >= front) {
                self.shared.lock().at_start = true;
                self.back = None;
                return Ok(());
            }
            let limit = self
                .cap
                .saturating_sub(behind + 1 + ahead.min(self.cap / 4));
            self.back = Some(Back {
                until: front,
                first,
                staged: VecDeque::new(),
                limit: limit.max(4),
            });
        }
        let Some(b) = self.back.as_mut() else {
            return Ok(());
        };
        let sample = match b.first.take() {
            Some(s) => Some(s),
            None => v.next_sample()?,
        };
        if let Some(s) = sample.filter(|s| s.time < b.until) {
            // far away pictures would be thrown out again: do not copy them
            let near = (b.limit as i64 * 5 / 4 + 2) * s.duration;
            let last = s.time + s.duration * 3 / 2 >= b.until;
            if last || s.time + near >= b.until {
                b.staged.push_back(Arc::new(v.copy(&s)?));
                if b.staged.len() > b.limit {
                    b.staged.pop_front();
                }
            } else {
                b.staged.clear();
            }
            return Ok(());
        }
        let staged = std::mem::take(&mut b.staged);
        self.back = None;
        let mut s = self.shared.lock();
        if staged.is_empty() {
            s.at_start = true;
            s.pending = s.pending.max(0);
            return Ok(());
        }
        for f in staged.into_iter().rev() {
            s.window.push_front(f);
        }
        while s.window.len() > self.cap && s.window.len() - 1 - s.index_of(s.cur) > self.cap / 4 {
            s.window.pop_back();
            s.at_end = false;
            self.in_place = false;
        }
        Ok(())
    }
}
