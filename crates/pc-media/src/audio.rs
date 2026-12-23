//! Sound output through WASAPI. The sound card's clock leads the pictures.

use crate::engine::Shared;
use crate::reader::{audio_tracks, init_thread, AudioReader, CHANNELS, RATE, TICKS};
use anyhow::Result;
use pc_core::sound::{Equalizer, Stretch};
use std::collections::VecDeque;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};

struct Output {
    client: IAudioClient,
    render: IAudioRenderClient,
    clock: IAudioClock,
    frequency: u64,
    size: u32,
    id: String,
}

/// The device Windows plays sound on at the moment.
fn default_device() -> Result<(IMMDevice, String)> {
    // SAFETY: COM calls; the returned string is freed after copying.
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let raw = dev.GetId()?;
        let id = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as *const _));
        Ok((dev, id))
    }
}

impl Output {
    fn open() -> Result<Output> {
        // SAFETY: WASAPI calls with valid arguments on a COM thread.
        unsafe {
            let (dev, id) = default_device()?;
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            let align = (CHANNELS * 4) as u16;
            let fmt = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
                nChannels: CHANNELS as u16,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * align as u32,
                nBlockAlign: align,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                1_200_000, // 120 ms
                0,
                &fmt,
                None,
            )?;
            let clock: IAudioClock = client.GetService()?;
            Ok(Output {
                render: client.GetService()?,
                frequency: clock.GetFrequency()?.max(1),
                clock,
                size: client.GetBufferSize()?,
                client,
                id,
            })
        }
    }

    fn stop(&self) {
        // SAFETY: plain calls; Reset is only valid while stopped.
        unsafe {
            let _ = self.client.Stop();
            let _ = self.client.Reset();
        }
    }

    /// Seconds played since the start.
    fn played(&self) -> Result<f64> {
        let mut p = 0u64;
        // SAFETY: out pointer is valid.
        unsafe { self.clock.GetPosition(&mut p, None)? };
        Ok(p as f64 / self.frequency as f64)
    }
}

pub(crate) fn run(path: &Path, shared: &Shared) {
    let no_sound = |e: Option<String>| {
        let mut s = shared.lock();
        s.sound = Some(false);
        s.sound_error = e;
        drop(s);
        shared.notify();
    };
    if init_thread().is_err() {
        return no_sound(None);
    }
    let tracks = audio_tracks(path);
    let Some(first) = tracks.first().map(|t| t.0) else {
        return no_sound(None);
    };
    {
        let mut s = shared.lock();
        s.tracks = tracks;
        s.track.get_or_insert(first);
    }
    let mut reader: Option<(u32, AudioReader)> = None;
    loop {
        let track = {
            let s = shared.lock();
            if s.quit {
                return;
            }
            s.track.unwrap_or(first)
        };
        if reader.as_ref().map(|r| r.0) != Some(track) {
            match AudioReader::open(path, track) {
                Ok(r) => {
                    reader = Some((track, r));
                    shared.lock().sound = Some(true);
                }
                Err(e) => return no_sound(Some(format!("{e:#}"))),
            }
            shared.notify();
            continue;
        }
        let Some((_, r)) = &reader else { continue };
        // opened before it is needed: the first time can take a second
        let result = Output::open().and_then(|o| {
            let mut s = shared.lock();
            s.sound = Some(true);
            s.sound_error = None;
            drop(s);
            let r = play(&o, r, track, shared);
            o.stop();
            r
        });
        match result {
            Ok(true) => return,
            Ok(false) => {}
            // no device, or it was unplugged: go on silently and try again
            Err(_) => {
                no_sound(Some("No sound device available".into()));
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(1) {
                    if shared.lock().quit {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                if shared.lock().playing {
                    // start anew at the current place
                    let mut s = shared.lock();
                    s.generation += 1;
                }
            }
        }
    }
}

/// Plays until the engine ends (true) or another track is chosen (false).
fn play(o: &Output, r: &AudioReader, track: u32, shared: &Shared) -> Result<bool> {
    let mut generation = u64::MAX;
    let mut queue: VecDeque<f32> = VecDeque::new();
    let mut eq = Equalizer::default();
    let mut stretch = Stretch::new(1.0);
    let mut running = false;
    let mut eof = false;
    let mut start = 0.0;
    let mut speed = 1.0;
    let mut written = 0u64;
    let mut volume = 0.0f32;
    let mut processed = Vec::new();
    loop {
        let (gen, ready, pos, gain, gains) = {
            let s = shared.lock();
            if s.quit {
                return Ok(true);
            }
            if s.track != Some(track) {
                return Ok(false);
            }
            if s.generation != generation {
                speed = s.speed;
            }
            (s.generation, s.ready(), s.position(), s.gain, s.equalizer)
        };
        if gen != generation && running {
            o.stop();
            running = false;
        }
        if !running {
            if !ready || gen == generation {
                shared.wait(20);
                if !ready {
                    continue;
                }
            }
            if gen == generation {
                continue;
            }
        }
        eq.set(gains);
        let mut fill = |queue: &mut VecDeque<f32>,
                        stretch: &mut Stretch,
                        need: usize,
                        skip_to: Option<f64>|
         -> Result<bool> {
            let mut skip = skip_to;
            while queue.len() < need {
                let Some((t, mut s)) = r.next()? else {
                    return Ok(true);
                };
                if let Some(to) = skip {
                    // cut or pad so that the sound starts exactly at `to`
                    let off = ((to - t as f64 / TICKS) * RATE as f64).round() as i64;
                    let have = (s.len() / CHANNELS) as i64;
                    if off >= have {
                        continue;
                    }
                    if off > 0 {
                        s.drain(..off as usize * CHANNELS);
                    } else {
                        let pad = (-off).min(RATE as i64 * 5) as usize * CHANNELS;
                        s.splice(0..0, std::iter::repeat_n(0.0, pad));
                    }
                    skip = None;
                }
                eq.process(&mut s);
                processed.clear();
                stretch.process(&s, &mut processed);
                queue.extend(&processed);
            }
            Ok(false)
        };
        let starting = !running;
        if starting {
            // headphones plugged in meanwhile: go on with the new device
            if default_device()?.1 != o.id {
                return Ok(false);
            }
            generation = gen;
            queue.clear();
            stretch = Stretch::new(speed);
            start = pos;
            written = 0;
            shared.scope().clear();
            r.seek((pos * TICKS) as i64)?;
            eof = fill(
                &mut queue,
                &mut stretch,
                o.size as usize * CHANNELS,
                Some(pos),
            )?;
            volume = gain;
        }
        // SAFETY: the buffer is written only between GetBuffer and ReleaseBuffer
        // and only as many frames as were asked for.
        unsafe {
            let free = o.size - o.client.GetCurrentPadding()?;
            if !eof {
                eof = fill(&mut queue, &mut stretch, free as usize * CHANNELS, None)?;
            }
            let n = (queue.len() / CHANNELS).min(free as usize);
            if n > 0 {
                let p = o.render.GetBuffer(n as u32)? as *mut f32;
                let out = std::slice::from_raw_parts_mut(p, n * CHANNELS);
                let step = (gain - volume) / n as f32;
                let mut scope = shared.scope();
                for frame in out.as_chunks_mut::<CHANNELS>().0 {
                    volume += step;
                    let sum: f32 = queue.iter().take(CHANNELS).sum();
                    scope.push(sum / CHANNELS as f32);
                    for v in frame {
                        *v = (queue.pop_front().unwrap_or(0.0) * volume).clamp(-1.0, 1.0);
                    }
                }
                drop(scope);
                volume = gain;
                o.render.ReleaseBuffer(n as u32, 0)?;
                written += n as u64;
            }
            if starting {
                o.client.Start()?;
                running = true;
                let mut s = shared.lock();
                if s.generation == gen {
                    s.base = start;
                    s.at = Some(Instant::now());
                }
            }
        }
        let played = o.played()?;
        shared.scope().heard((played * RATE as f64) as u64);
        // after the last sample the clock runs on by itself
        if played > 0.0 && played < written as f64 / RATE as f64 - 0.02 {
            let mut s = shared.lock();
            if s.generation == gen && s.at.is_some() {
                s.sync(start + played * speed);
            }
        }
        // SAFETY: plain query of the running client.
        if eof && queue.is_empty() && unsafe { o.client.GetCurrentPadding()? } == 0 {
            let mut s = shared.lock();
            if s.generation == gen {
                s.sound_finished(start + written as f64 / RATE as f64 * speed);
            }
            let ended = !s.playing;
            drop(s);
            if ended {
                shared.wake();
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
