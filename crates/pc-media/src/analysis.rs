//! Measuring in the background: whole files once through, and the current picture
//! or moment for as long as somebody looks at it.
//!
//! Files are read a second time for this, apart from the playback, so volume, speed
//! and equalizer do not change a value.

use crate::reader::{AudioReader, Format, Frame, VideoReader, TICKS};
use anyhow::Result;
use pc_core::loudness::{Loudness, Meter};
use pc_core::picture::{measure, vectors, waveform, Graph, Stats};
use pc_core::spectrum::{power_db, Analyser};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};

/// How often a running job asks the UI to look.
const NEWS: Duration = Duration::from_millis(250);

type Wake = Arc<dyn Fn() + Send + Sync>;

/// Playback goes first.
fn step_back() {
    // SAFETY: only changes the priority of this thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

// ---- whole files ----

/// A file being measured. Dropping it stops the work.
pub struct Job<T> {
    data: Arc<Mutex<T>>,
    stop: Arc<AtomicBool>,
}

impl<T: Scan> Job<T> {
    fn start(wake: Wake, work: impl FnOnce(&Run<T>) -> Result<()> + Send + 'static) -> Job<T> {
        let job = Job {
            data: Arc::new(Mutex::new(T::default())),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let run = Run {
            data: job.data.clone(),
            stop: job.stop.clone(),
            wake,
        };
        std::thread::spawn(move || {
            step_back();
            let e = work(&run).err().map(|e| format!("{e:#}"));
            run.lock().end(e);
            (run.wake)();
        });
        job
    }

    pub fn lock(&self) -> MutexGuard<'_, T> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub trait Scan: Default + Send + 'static {
    fn end(&mut self, error: Option<String>);
}

struct Run<T> {
    data: Arc<Mutex<T>>,
    stop: Arc<AtomicBool>,
    wake: Wake,
}

impl<T> Run<T> {
    fn lock(&self) -> MutexGuard<'_, T> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Rows of the spectrogram, equal musical steps between the two frequencies.
pub const ROWS: usize = 240;
pub const LOWEST: f32 = 20.0;
pub const HIGHEST: f32 = 20_000.0;
/// Quietest level of the spectrogram in dB; 255 stands for 0 dB.
pub const FLOOR: f32 = -120.0;
/// Samples per transform of the spectrogram.
pub const SCAN_SIZE: usize = 4096;
const COLUMNS: f64 = 1200.0;

/// The sound of a whole file.
#[derive(Default)]
pub struct SoundScan {
    pub done: bool,
    pub error: Option<String>,
    /// Seconds measured so far, and all there are (0 if unknown).
    pub seconds: f64,
    pub length: f64,
    pub rate: u32,
    pub channels: usize,
    pub codec: String,
    /// `ROWS` values per column, low notes first.
    pub columns: Vec<u8>,
    pub column_seconds: f64,
    /// Loudness of the last 0.4 s and 3 s in LUFS, one value every 0.1 s. The first
    /// values belong to 0.4 s and 3 s. The second list comes at the end.
    pub momentary: Vec<f32>,
    pub short_term: Vec<f32>,
    pub result: Option<Loudness>,
}

impl Scan for SoundScan {
    fn end(&mut self, error: Option<String>) {
        self.done = true;
        self.error = error;
    }
}

/// Steps of a transform that belong to each row between two frequencies.
fn steps_of_rows((low, high): (f32, f32), size: usize, rate: f64) -> Vec<Option<(usize, usize)>> {
    let edge = |i: usize| {
        let hz = low * (high / low).powf(i as f32 / ROWS as f32);
        (f64::from(hz) * size as f64 / rate).round() as usize
    };
    let last = size / 2;
    (0..ROWS)
        .map(|i| {
            let a = edge(i);
            (a <= last).then(|| (a, edge(i + 1).clamp(a + 1, last + 1)))
        })
        .collect()
}

/// Adds the strongest step of each row.
fn add_rows(sum: &mut [f32], rows: &[Option<(usize, usize)>], power: &[f32]) {
    for (s, r) in sum.iter_mut().zip(rows) {
        if let Some((a, z)) = *r {
            *s += power[a..z].iter().fold(0.0f32, |m, v| m.max(*v));
        }
    }
}

/// Power as a level of the spectrogram.
fn level(power: f32) -> u8 {
    ((1.0 - power_db(power) / FLOOR).clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Loudness and spectrogram of a sound track, the first one without `track`.
pub fn scan_sound(path: &Path, track: Option<u32>, wake: Wake) -> Job<SoundScan> {
    let path = path.to_path_buf();
    Job::start(wake, move |run| sound(&path, track, run))
}

fn sound(path: &Path, track: Option<u32>, run: &Run<SoundScan>) -> Result<()> {
    let r = AudioReader::open_unchanged(path, track)?;
    let (rate, n) = (f64::from(r.rate), r.channels);
    let length = r.duration as f64 / TICKS;
    let hop = SCAN_SIZE / 2;
    let column = (length / COLUMNS).max(hop as f64 / rate);
    {
        let mut s = run.lock();
        (s.rate, s.channels, s.length) = (r.rate, n, length);
        (s.codec, s.column_seconds) = (r.codec.clone(), column);
    }
    let analyser = Analyser::new(SCAN_SIZE);
    let rows = steps_of_rows((LOWEST, HIGHEST), SCAN_SIZE, rate);
    let mut meter = Meter::new(r.rate, n);
    let mut kept: Vec<f32> = Vec::new();
    // transforms done, and the sum for the column being filled
    let (mut at, mut sum, mut in_sum) = (0u64, vec![0f32; ROWS], 0u32);
    let (mut frames, mut told, mut shown) = (0u64, Instant::now(), 0);
    let mut finished = 0usize;
    let close = |sum: &mut Vec<f32>, in_sum: &mut u32| -> Vec<u8> {
        let k = 1.0 / (*in_sum).max(1) as f32;
        *in_sum = 0;
        sum.iter_mut()
            .map(|v| level(std::mem::take(v) * k))
            .collect()
    };
    while let Some((_, block)) = r.next()? {
        if run.stopped() {
            return Ok(());
        }
        meter.push(&block);
        frames += (block.len() / n.max(1)) as u64;
        kept.extend_from_slice(&block);
        let mut used = 0;
        let mut fresh = Vec::new();
        while kept.len() - used >= SCAN_SIZE * n {
            let middle = (at as f64 * hop as f64 + hop as f64) / rate;
            while (middle / column) as usize > finished {
                fresh.extend(close(&mut sum, &mut in_sum));
                finished += 1;
            }
            let p = analyser.power(&kept[used..], n);
            add_rows(&mut sum, &rows, &p);
            in_sum += 1;
            at += 1;
            used += hop * n;
        }
        kept.drain(..used);
        let news = told.elapsed() >= NEWS;
        if news || !fresh.is_empty() {
            let mut s = run.lock();
            s.columns.extend(fresh);
            if news {
                s.seconds = frames as f64 / rate;
                let m = meter.momentary(shown);
                shown += m.len();
                s.momentary.extend(m);
                drop(s);
                told = Instant::now();
                (run.wake)();
            }
        }
    }
    let mut s = run.lock();
    if in_sum > 0 {
        s.columns.extend(close(&mut sum, &mut in_sum));
    }
    s.seconds = frames as f64 / rate;
    s.momentary.extend(meter.momentary(shown));
    s.short_term = meter.short_term();
    s.result = Some(meter.finish());
    Ok(())
}

/// Values of one picture of a video, see [`Stats`].
#[derive(Clone, Copy, Debug)]
pub struct Point {
    /// In 100 ns.
    pub time: i64,
    pub duration: i64,
    pub min: u16,
    pub max: u16,
    pub mean: f32,
    pub deviation: f32,
    pub sharpness: f32,
    pub change: Option<f32>,
}

/// All pictures of a video.
#[derive(Default)]
pub struct VideoScan {
    pub done: bool,
    pub error: Option<String>,
    pub length: f64,
    pub format: Option<Arc<Format>>,
    pub points: Vec<Point>,
}

impl Scan for VideoScan {
    fn end(&mut self, error: Option<String>) {
        self.done = true;
        self.error = error;
    }
}

impl VideoScan {
    /// Mean picture rate, and the shortest and longest time between two pictures in
    /// milliseconds, from the times in the file.
    pub fn rate(&self) -> Option<(f64, f64, f64)> {
        let (a, z) = (self.points.first()?, self.points.last()?);
        let gaps = || self.points.windows(2).map(|w| w[1].time - w[0].time);
        let ms = |t: i64| t as f64 / TICKS * 1e3;
        let (short, long) = (gaps().min()?, gaps().max()?);
        let all = (z.time - a.time) as f64 / TICKS;
        (all > 0.0).then(|| ((self.points.len() - 1) as f64 / all, ms(short), ms(long)))
    }
}

/// Measures every picture of a video.
pub fn scan_video(path: &Path, hardware: bool, wake: Wake) -> Job<VideoScan> {
    let path = path.to_path_buf();
    Job::start(wake, move |run| video(&path, hardware, run))
}

fn video(path: &Path, hardware: bool, run: &Run<VideoScan>) -> Result<()> {
    let mut r = VideoReader::open(path, hardware)?;
    r.seek(0)?;
    {
        let mut s = run.lock();
        s.length = r.duration as f64 / TICKS;
        s.format = Some(r.format().clone());
    }
    let mut before: Option<Frame> = None;
    let mut told = Instant::now();
    while let Some(sample) = r.next_sample()? {
        if run.stopped() {
            return Ok(());
        }
        let f = r.copy(&sample)?;
        let same = before.as_ref().filter(|b| b.format == f.format);
        let m = measure(&f.planes(), same.map(|b| b.luma()), f.format.limits());
        run.lock().points.push(Point {
            time: f.time,
            duration: f.duration,
            min: m.min,
            max: m.max,
            mean: m.mean as f32,
            deviation: m.deviation as f32,
            sharpness: m.sharpness as f32,
            change: m.change.map(|v| v as f32),
        });
        before = Some(f);
        if told.elapsed() >= NEWS {
            told = Instant::now();
            (run.wake)();
        }
    }
    Ok(())
}

// ---- the current picture and moment ----

type Slot<Q> = Arc<(Mutex<(Option<Q>, bool)>, Condvar)>;

/// Does the newest of the asked jobs and leaves out the ones in between.
struct Newest<Q, A> {
    slot: Slot<Q>,
    answer: Arc<Mutex<Option<Arc<A>>>>,
}

impl<Q: Send + 'static, A: Send + Sync + 'static> Newest<Q, A> {
    /// `start` runs in the new thread and gives back the work for each question.
    fn new<W: FnMut(Q) -> Option<A>>(
        wake: Wake,
        start: impl FnOnce() -> W + Send + 'static,
    ) -> Newest<Q, A> {
        Newest::patient(wake, move || {
            let mut work = start();
            move |q, _: &dyn Fn() -> bool| work(q)
        })
    }

    /// For long work: it also gets a function that tells whether the answer is no
    /// longer wanted. Then it may give up, and the answer before stays.
    fn patient<W: FnMut(Q, &dyn Fn() -> bool) -> Option<A>>(
        wake: Wake,
        start: impl FnOnce() -> W + Send + 'static,
    ) -> Newest<Q, A> {
        let me = Newest {
            slot: Slot::default(),
            answer: Arc::default(),
        };
        let (slot, answer) = (me.slot.clone(), me.answer.clone());
        std::thread::spawn(move || {
            step_back();
            let mut work = start();
            loop {
                let mut g = slot.0.lock().unwrap_or_else(|e| e.into_inner());
                let q = loop {
                    if g.1 {
                        return;
                    }
                    if let Some(q) = g.0.take() {
                        break q;
                    }
                    g = slot.1.wait(g).unwrap_or_else(|e| e.into_inner());
                };
                drop(g);
                let old = || {
                    let g = slot.0.lock().unwrap_or_else(|e| e.into_inner());
                    g.1 || g.0.is_some()
                };
                let a = work(q, &old).map(Arc::new);
                if a.is_none() && old() {
                    continue;
                }
                *answer.lock().unwrap_or_else(|e| e.into_inner()) = a;
                wake();
            }
        });
        me
    }

    fn ask(&self, q: Q) {
        self.slot.0.lock().unwrap_or_else(|e| e.into_inner()).0 = Some(q);
        self.slot.1.notify_one();
    }

    fn answer(&self) -> Option<Arc<A>> {
        self.answer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl<Q, A> Drop for Newest<Q, A> {
    fn drop(&mut self) {
        self.slot.0.lock().unwrap_or_else(|e| e.into_inner()).1 = true;
        self.slot.1.notify_one();
    }
}

/// Measured values and graphs of one picture.
pub struct Picture {
    pub time: i64,
    pub format: Arc<Format>,
    pub stats: Stats,
    pub waveform: Graph,
    pub vectors: Graph,
}

pub struct PictureMeter(Newest<(Arc<Frame>, Option<Arc<Frame>>), Picture>);

impl PictureMeter {
    pub fn new(wake: Wake) -> PictureMeter {
        PictureMeter(Newest::new(wake, || {
            |(f, before): (Arc<Frame>, Option<Arc<Frame>>)| {
                let p = f.planes();
                let same = before.as_ref().filter(|b| b.format == f.format);
                Some(Picture {
                    time: f.time,
                    stats: measure(&p, same.map(|b| b.luma()), f.format.limits()),
                    waveform: waveform(&p, 512).graph(),
                    vectors: vectors(&p).thicker().graph(),
                    format: f.format.clone(),
                })
            }
        }))
    }
    pub fn ask(&self, f: Arc<Frame>, before: Option<Arc<Frame>>) {
        self.0.ask((f, before));
    }
    pub fn answer(&self) -> Option<Arc<Picture>> {
        self.0.answer()
    }
}

/// Levels around one moment.
pub struct Moment {
    /// Middle of the measured samples in seconds.
    pub time: f64,
    pub rate: u32,
    pub channels: usize,
    pub size: usize,
    /// Mean power of the channels, one value every `rate / size` Hz.
    pub power: Vec<f32>,
}

impl Moment {
    pub fn step(&self) -> f32 {
        self.rate as f32 / self.size as f32
    }
}

pub struct SoundMeter(Newest<(f64, usize), Moment>);

impl SoundMeter {
    pub fn new(path: &Path, track: Option<u32>, wake: Wake) -> SoundMeter {
        let path = path.to_path_buf();
        SoundMeter(Newest::new(wake, move || {
            let mut source = Source::new(path, track);
            let mut analyser = Analyser::new(SCAN_SIZE);
            move |(time, size)| {
                if analyser.size() != size {
                    analyser = Analyser::new(size);
                }
                source.around(time, size).ok().map(|(s, rate, n)| Moment {
                    time,
                    rate,
                    channels: n,
                    size,
                    power: analyser.power(&s, n),
                })
            }
        }))
    }
    /// `size` samples around `time` in seconds; a power of two.
    pub fn ask(&self, time: f64, size: usize) {
        self.0.ask((time, size));
    }
    pub fn answer(&self) -> Option<Arc<Moment>> {
        self.0.answer()
    }
}

/// A part of the spectrogram, asked for with its own fineness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// Seconds.
    pub from: f64,
    pub to: f64,
    /// Hz.
    pub low: f32,
    pub high: f32,
    pub columns: usize,
    /// Samples per transform; a power of two.
    pub size: usize,
}

/// `ROWS` levels per column as in [`SoundScan`], low notes first.
pub struct Detail {
    pub cut: Cut,
    pub levels: Vec<u8>,
}

/// Measures parts of the spectrogram again, as fine as the screen can show them.
pub struct DetailMeter(Newest<Cut, Detail>);

impl DetailMeter {
    pub fn new(path: &Path, track: Option<u32>, wake: Wake) -> DetailMeter {
        let path = path.to_path_buf();
        DetailMeter(Newest::patient(wake, move || {
            let mut source = Source::new(path, track);
            move |cut: Cut, old: &dyn Fn() -> bool| detail(&mut source, cut, old).ok().flatten()
        }))
    }
    pub fn ask(&self, cut: Cut) {
        self.0.ask(cut);
    }
    pub fn answer(&self) -> Option<Arc<Detail>> {
        self.0.answer()
    }
}

fn detail(source: &mut Source, cut: Cut, old: &dyn Fn() -> bool) -> Result<Option<Detail>> {
    let rate = f64::from(source.reader()?.rate);
    let analyser = Analyser::new(cut.size);
    let rows = steps_of_rows((cut.low, cut.high), cut.size, rate);
    let width = (cut.to - cut.from) / cut.columns.max(1) as f64;
    // wide columns are the mean of transforms that overlap by half, as in the whole track
    let share = (width * rate / (cut.size / 2) as f64).round().max(1.0) as usize;
    let mut levels = Vec::with_capacity(cut.columns * ROWS);
    let mut sum = vec![0f32; ROWS];
    for c in 0..cut.columns {
        if old() {
            return Ok(None);
        }
        sum.fill(0.0);
        for k in 0..share {
            let t = cut.from + (c as f64 + (k as f64 + 0.5) / share as f64) * width;
            let (s, _, n) = source.around(t, cut.size)?;
            add_rows(&mut sum, &rows, &analyser.power(&s, n));
        }
        levels.extend(sum.iter().map(|v| level(v / share as f32)));
    }
    Ok(Some(Detail { cut, levels }))
}

/// The decoded sound around the last asked place.
struct Source {
    path: PathBuf,
    track: Option<u32>,
    reader: Option<AudioReader>,
    /// Interleaved samples; the first one is number `start` of its channel.
    kept: VecDeque<f32>,
    start: i64,
    ended: bool,
}

impl Source {
    fn new(path: PathBuf, track: Option<u32>) -> Source {
        Source {
            path,
            track,
            reader: None,
            kept: VecDeque::new(),
            start: 0,
            ended: false,
        }
    }

    fn reader(&mut self) -> Result<&AudioReader> {
        if self.reader.is_none() {
            self.reader = Some(AudioReader::open_unchanged(&self.path, self.track)?);
        }
        match &self.reader {
            Some(r) => Ok(r),
            None => anyhow::bail!("no sound"),
        }
    }

    fn around(&mut self, time: f64, size: usize) -> Result<(Vec<f32>, u32, usize)> {
        self.reader()?;
        let Some(r) = &self.reader else {
            anyhow::bail!("no sound")
        };
        let (rate, n) = (i64::from(r.rate), r.channels.max(1));
        let from = (time * rate as f64).round() as i64 - size as i64 / 2;
        let to = from + size as i64;
        let mut end = self.start + (self.kept.len() / n) as i64;
        // reading on is cheaper than a jump of up to two seconds
        if self.kept.is_empty() || from.max(0) < self.start || from > end + 2 * rate {
            // a little earlier: decoders need a start-up after a jump
            let t = (from as f64 / rate as f64 - 0.2).max(0.0);
            let mut t = (t * TICKS) as i64;
            if r.duration > 0 {
                // a place behind the end is an error for some files
                t = t.min(r.duration);
            }
            r.seek(t)?;
            self.kept.clear();
            self.ended = false;
            end = i64::MIN;
        }
        while end < to && !self.ended {
            match r.next()? {
                Some((t, block)) => {
                    if self.kept.is_empty() {
                        self.start = (t as f64 / TICKS * rate as f64).round() as i64;
                    }
                    self.kept.extend(block);
                    end = self.start + (self.kept.len() / n) as i64;
                }
                None => self.ended = true,
            }
            // keep one second before the wanted place
            let old = (from - rate - self.start).max(0) as usize * n;
            if old < self.kept.len() {
                self.kept.drain(..old);
                self.start += (old / n) as i64;
            }
        }
        // silence before the start and after the end
        let s = (from..to)
            .flat_map(|i| (0..n).map(move |c| (i, c)))
            .map(|(i, c)| {
                usize::try_from(i - self.start)
                    .ok()
                    .and_then(|i| self.kept.get(i * n + c))
                    .copied()
                    .unwrap_or(0.0)
            })
            .collect();
        Ok((s, r.rate, n))
    }
}
