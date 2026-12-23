//! Reads decoded pictures and sound from a file with the source reader.
//!
//! Pictures stay in the decoder's own format (NV12, or P010 for 10 bit) and are
//! converted to RGB on the graphics card when they are drawn.

use anyhow::{bail, Context, Result};
use pc_core::picture::Planes;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};
use windows::core::{Interface, GUID, HSTRING, PROPVARIANT};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

const FIRST_VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const FIRST_AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const MEDIA_SOURCE: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;
const EOS: u32 = MF_SOURCE_READERF_ENDOFSTREAM.0 as u32;
const TYPE_CHANGED: u32 = MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32;

/// Media Foundation counts time in units of 100 ns.
pub const TICKS: f64 = 1e7;
pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

/// COM for this thread and Media Foundation for the process. Media Foundation is
/// never shut down: decoding threads may still finish while the program ends.
pub fn init_thread() -> Result<()> {
    static MF: Once = Once::new();
    static OK: Mutex<Option<String>> = Mutex::new(None);
    // SAFETY: plain initialisation calls.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MF.call_once(|| {
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                *OK.lock().unwrap_or_else(|p| p.into_inner()) = Some(e.to_string());
            }
        });
    }
    match &*OK.lock().unwrap_or_else(|p| p.into_inner()) {
        Some(e) => bail!("Media Foundation is not available: {e}"),
        None => Ok(()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    Bt601,
    Bt709,
    Bt2020,
}

impl Matrix {
    /// Shares of Cr in red, Cb in green, Cr in green (both taken off), Cb in blue.
    pub fn shares(self) -> [f32; 4] {
        match self {
            Matrix::Bt601 => [1.402, 0.344_136, 0.714_136, 1.772],
            Matrix::Bt709 => [1.5748, 0.187_324, 0.468_124, 1.8556],
            Matrix::Bt2020 => [1.4746, 0.164_553, 0.571_353, 1.8814],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Sdr,
    Pq,
    Hlg,
}

/// How the pictures of a video are stored and meant to be shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Format {
    /// Visible picture.
    pub width: u32,
    pub height: u32,
    crop_x: u32,
    crop_y: u32,
    buf_height: u32,
    pub ten_bit: bool,
    /// Clockwise quarter turns needed to show the picture upright.
    pub turns: u8,
    /// Width of a pixel divided by its height.
    pub pixel_aspect: f32,
    pub matrix: Matrix,
    pub full_range: bool,
    pub transfer: Transfer,
    pub fps: f64,
}

impl Format {
    /// Size on screen at 100 %, after rotation and pixel shape.
    pub fn display_size(&self) -> (f32, f32) {
        let w = self.width as f32 * self.pixel_aspect;
        let h = self.height as f32;
        if self.turns % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }

    /// Code values of black and white in the luma.
    pub fn limits(&self) -> (u16, u16) {
        match (self.full_range, self.ten_bit) {
            (false, false) => (16, 235),
            (false, true) => (64, 940),
            (true, false) => (0, 255),
            (true, true) => (0, 1023),
        }
    }

    /// Red, green and blue as stored, 0 to 1 between black and white. Nothing is
    /// cut off, and HDR is not converted.
    pub fn rgb(&self, [y, cb, cr]: [u16; 3]) -> [f32; 3] {
        let (black, white) = self.limits();
        let unit = if self.ten_bit { 4.0 } else { 1.0 };
        let y = (f32::from(y) - f32::from(black)) / f32::from(white - black);
        let c = if self.full_range {
            f32::from(white)
        } else {
            224.0 * unit
        };
        let [cb, cr] = [cb, cr].map(|v| (f32::from(v) - 128.0 * unit) / c);
        let m = self.matrix.shares();
        [y + m[0] * cr, y - m[1] * cb - m[2] * cr, y + m[3] * cb]
    }

    pub fn frame_bytes(&self) -> usize {
        let chroma = 2 * self.width.div_ceil(2) as usize * self.height.div_ceil(2) as usize;
        let n = self.width as usize * self.height as usize + chroma;
        if self.ten_bit {
            n * 2
        } else {
            n
        }
    }
}

type Pool = Arc<Mutex<Vec<Vec<u8>>>>;

/// One decoded picture: luma rows, then interleaved chroma rows, without padding.
pub struct Frame {
    /// Start time and length in 100 ns.
    pub time: i64,
    pub duration: i64,
    pub format: Arc<Format>,
    pub data: Vec<u8>,
    pool: Pool,
}

impl Frame {
    pub fn luma(&self) -> &[u8] {
        &self.data[..self.luma_len()]
    }
    pub fn chroma(&self) -> &[u8] {
        &self.data[self.luma_len()..]
    }
    fn luma_len(&self) -> usize {
        let n = self.format.width as usize * self.format.height as usize;
        if self.format.ten_bit {
            n * 2
        } else {
            n
        }
    }
    pub fn end(&self) -> i64 {
        self.time + self.duration
    }
    pub fn planes(&self) -> Planes<'_> {
        Planes {
            luma: self.luma(),
            chroma: self.chroma(),
            width: self.format.width as usize,
            height: self.format.height as usize,
            ten_bit: self.format.ten_bit,
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        // keep a few buffers: fresh memory costs a page fault per 4 KB
        if let Ok(mut p) = self.pool.lock() {
            if p.len() < 8 {
                p.push(std::mem::take(&mut self.data));
            }
        }
    }
}

struct Gpu {
    context: ID3D11DeviceContext,
    device: ID3D11Device,
    manager: IMFDXGIDeviceManager,
    staging: Option<(ID3D11Texture2D, u32, u32, i32)>,
}

impl Gpu {
    fn new() -> Result<Gpu> {
        // SAFETY: D3D11 calls with valid out pointers.
        unsafe {
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.context("no Direct3D device")?;
            let context: ID3D11DeviceContext = context.context("no Direct3D context")?;
            let mt: ID3D11Multithread = device.cast()?;
            let _ = mt.SetMultithreadProtected(true);
            let mut token = 0;
            let mut manager = None;
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager: IMFDXGIDeviceManager = manager.context("no device manager")?;
            manager.ResetDevice(&device, token)?;
            Ok(Gpu {
                context,
                device,
                manager,
                staging: None,
            })
        }
    }
}

fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

fn seek(r: &IMFSourceReader, time: i64) -> Result<()> {
    let pv = PROPVARIANT::from(time.max(0));
    // SAFETY: GUID_NULL means a time in 100 ns units.
    unsafe { r.SetCurrentPosition(&GUID::zeroed(), &pv)? };
    Ok(())
}

fn open_reader(path: &Path, gpu: Option<&Gpu>, convert: bool) -> Result<IMFSourceReader> {
    // SAFETY: Media Foundation calls with valid arguments.
    unsafe {
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 4)?;
        let attrs = attrs.context("no attributes")?;
        if let Some(g) = gpu {
            attrs.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &g.manager)?;
            attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        }
        if convert {
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        }
        let r = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs)
            .context("Windows cannot read this file")?;
        r.SetStreamSelection(ALL_STREAMS, false)?;
        Ok(r)
    }
}

/// Length of the file in 100 ns, 0 if unknown.
fn duration_of(r: &IMFSourceReader) -> i64 {
    // SAFETY: presentation attribute of the media source.
    unsafe {
        r.GetPresentationAttribute(MEDIA_SOURCE, &MF_PD_DURATION)
            .ok()
            .and_then(|pv| u64::try_from(&pv).ok())
            .map_or(0, |d| d as i64)
    }
}

/// A decoded picture that has not been copied out of the decoder yet.
pub struct Sample {
    sample: IMFSample,
    pub time: i64,
    pub duration: i64,
}

pub struct VideoReader {
    reader: IMFSourceReader,
    gpu: Option<Gpu>,
    format: Arc<Format>,
    pool: Pool,
    pub duration: i64,
    pub codec: String,
    /// Taken off all times.
    offset: i64,
}

impl VideoReader {
    /// Opens the first video track. `hardware` uses the graphics card where it can.
    pub fn open(path: &Path, hardware: bool) -> Result<VideoReader> {
        init_thread()?;
        if hardware {
            if let Ok(gpu) = Gpu::new() {
                if let Ok(r) = Self::open_with(path, Some(gpu), false) {
                    return Ok(r);
                }
            }
        }
        Self::open_with(path, None, false).or_else(|_| Self::open_with(path, None, true))
    }

    fn open_with(path: &Path, gpu: Option<Gpu>, convert: bool) -> Result<VideoReader> {
        let reader = open_reader(path, gpu.as_ref(), convert)?;
        // SAFETY: media type calls on the selected stream.
        unsafe {
            let native = reader
                .GetNativeMediaType(FIRST_VIDEO, 0)
                .context("this file has no video")?;
            reader.SetStreamSelection(FIRST_VIDEO, true)?;
            let subtype = native.GetGUID(&MF_MT_SUBTYPE)?;
            let codec = codec_name(&subtype);
            let formats: &[GUID] = if convert {
                &[MFVideoFormat_NV12]
            } else if subtype == MFVideoFormat_VP90 {
                // this decoder accepts P010 for 8 bit videos and then never delivers
                &[MFVideoFormat_NV12, MFVideoFormat_P010]
            } else {
                &[MFVideoFormat_P010, MFVideoFormat_NV12]
            };
            let mut done = Err(anyhow::anyhow!("no decoder"));
            for f in formats {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, f)?;
                done = reader
                    .SetCurrentMediaType(FIRST_VIDEO, None, &t)
                    .map_err(anyhow::Error::from);
                if done.is_ok() {
                    break;
                }
            }
            done.with_context(|| format!("Windows has no decoder for {codec} video"))?;
            let format = Arc::new(read_format(&reader, &native)?);
            let mut v = VideoReader {
                duration: duration_of(&reader),
                reader,
                gpu,
                format,
                pool: Pool::default(),
                codec,
                offset: 0,
            };
            // Media Foundation ignores the edit list of MP4 files: pictures come
            // later than meant by the reordering delay of the encoder, usually two
            // pictures. Taking it off keeps sound and picture together.
            let first = v.next_sample()?.context("this file has no pictures")?;
            if first.time < (0.25 * TICKS) as i64 {
                v.offset = first.time;
            }
            // WebM files report half the frame rate: trust the times instead
            let mut gaps = Vec::new();
            let mut last = first.time;
            while gaps.len() < 5 {
                let Some(s) = v.next_sample()? else { break };
                gaps.push(s.time + v.offset - last);
                last = s.time + v.offset;
            }
            gaps.sort_unstable();
            if let Some(gap) = gaps.get(gaps.len() / 2).filter(|g| **g > 0) {
                let fps = TICKS / *gap as f64;
                if (fps / v.format.fps - 1.0).abs() > 0.2 {
                    let mut f = (*v.format).clone();
                    f.fps = fps;
                    v.format = Arc::new(f);
                }
            }
            Ok(v)
        }
    }

    pub fn format(&self) -> &Arc<Format> {
        &self.format
    }

    pub fn is_hardware(&self) -> bool {
        self.gpu.is_some()
    }

    /// Continues at the last key frame at or before `time`.
    pub fn seek(&self, time: i64) -> Result<()> {
        let mut t = time.saturating_add(self.offset);
        if self.duration > 0 {
            // a place behind the end is an error for some containers
            t = t.min(self.duration);
        }
        seek(&self.reader, t)
    }

    /// Decodes the next picture, None at the end.
    pub fn next_sample(&mut self) -> Result<Option<Sample>> {
        // SAFETY: out pointers are valid for the call.
        unsafe {
            loop {
                let (mut flags, mut time) = (0u32, 0i64);
                let mut sample: Option<IMFSample> = None;
                self.reader.ReadSample(
                    FIRST_VIDEO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut time),
                    Some(&mut sample),
                )?;
                if flags & TYPE_CHANGED != 0 {
                    let native = self.reader.GetNativeMediaType(FIRST_VIDEO, 0)?;
                    self.format = Arc::new(read_format(&self.reader, &native)?);
                }
                if let Some(sample) = sample {
                    let duration = sample
                        .GetSampleDuration()
                        .ok()
                        .filter(|d| *d > 0)
                        .unwrap_or((TICKS / self.format.fps) as i64);
                    return Ok(Some(Sample {
                        sample,
                        time: time - self.offset,
                        duration,
                    }));
                }
                if flags & EOS != 0 {
                    return Ok(None);
                }
            }
        }
    }

    /// Copies the picture out of the decoder.
    pub fn copy(&mut self, s: &Sample) -> Result<Frame> {
        let f = self.format.clone();
        let mut data = self
            .pool
            .lock()
            .ok()
            .and_then(|mut p| p.pop())
            .unwrap_or_default();
        data.resize(f.frame_bytes(), 0);
        // SAFETY: the buffer stays locked or mapped while its rows are read, and
        // copy_planes only reads inside the size the decoder reports.
        unsafe {
            let buffer = s.sample.GetBufferByIndex(0)?;
            let dxgi = self
                .gpu
                .as_mut()
                .and_then(|g| buffer.cast::<IMFDXGIBuffer>().ok().map(|b| (g, b)));
            if let Some((gpu, dxgi)) = dxgi {
                let mut tex: Option<ID3D11Texture2D> = None;
                dxgi.GetResource(
                    &ID3D11Texture2D::IID,
                    &mut tex as *mut _ as *mut *mut core::ffi::c_void,
                )?;
                let tex = tex.context("no texture")?;
                let sub = dxgi.GetSubresourceIndex()?;
                let mut d = D3D11_TEXTURE2D_DESC::default();
                tex.GetDesc(&mut d);
                let key = (d.Width, d.Height, d.Format.0);
                if gpu.staging.as_ref().map(|s| (s.1, s.2, s.3)) != Some(key) {
                    let desc = D3D11_TEXTURE2D_DESC {
                        ArraySize: 1,
                        MipLevels: 1,
                        Usage: D3D11_USAGE_STAGING,
                        BindFlags: 0,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        MiscFlags: 0,
                        ..d
                    };
                    let mut t = None;
                    gpu.device.CreateTexture2D(&desc, None, Some(&mut t))?;
                    gpu.staging = Some((t.context("no staging texture")?, key.0, key.1, key.2));
                }
                let staging = &gpu.staging.as_ref().context("no staging texture")?.0;
                gpu.context
                    .CopySubresourceRegion(staging, 0, 0, 0, 0, &tex, sub, None);
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                gpu.context
                    .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                copy_planes(
                    map.pData as *const u8,
                    map.RowPitch as usize,
                    d.Height as usize,
                    &f,
                    &mut data,
                );
                gpu.context.Unmap(staging, 0);
            } else if let Ok(b2) = buffer.cast::<IMF2DBuffer>() {
                let (mut p, mut pitch) = (std::ptr::null_mut(), 0i32);
                b2.Lock2D(&mut p, &mut pitch)?;
                let ok = pitch > 0;
                if ok {
                    copy_planes(p, pitch as usize, f.buf_height as usize, &f, &mut data);
                }
                b2.Unlock2D()?;
                if !ok {
                    bail!("unsupported picture layout");
                }
            } else {
                let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
                buffer.Lock(&mut p, None, Some(&mut len))?;
                let bh = f.buf_height as usize;
                let pitch = len as usize * 2 / (bh * 3);
                let ok = pitch * bh * 3 / 2 <= len as usize
                    && pitch >= (f.crop_x + f.width) as usize * if f.ten_bit { 2 } else { 1 };
                if ok {
                    copy_planes(p, pitch, bh, &f, &mut data);
                }
                buffer.Unlock()?;
                if !ok {
                    bail!("unsupported picture layout");
                }
            }
        }
        Ok(Frame {
            time: s.time,
            duration: s.duration,
            format: f,
            data,
            pool: self.pool.clone(),
        })
    }
}

/// Copies the visible part of an NV12 or P010 picture.
///
/// # Safety
/// `src` must hold `rows` luma rows and `rows / 2` chroma rows of `pitch` bytes.
unsafe fn copy_planes(src: *const u8, pitch: usize, rows: usize, f: &Format, out: &mut [u8]) {
    let px = if f.ten_bit { 2 } else { 1 };
    let (w, h) = (f.width as usize, f.height as usize);
    let (cx, cy) = (f.crop_x as usize, f.crop_y as usize);
    let row = w * px;
    let crow = w.div_ceil(2) * 2 * px;
    let (y_out, c_out) = out.split_at_mut(row * h);
    for (y, line) in y_out.chunks_exact_mut(row).enumerate() {
        // SAFETY: cy + y is inside the picture.
        unsafe {
            std::ptr::copy_nonoverlapping(
                src.add((cy + y) * pitch + cx * px),
                line.as_mut_ptr(),
                row,
            );
        }
    }
    let chroma_rows = rows / 2;
    for (y, line) in c_out.chunks_exact_mut(crow).enumerate() {
        let sy = (cy / 2 + y).min(chroma_rows.saturating_sub(1));
        // SAFETY: sy is inside the chroma plane that follows the luma plane.
        unsafe {
            std::ptr::copy_nonoverlapping(
                src.add((rows + sy) * pitch + cx / 2 * 2 * px),
                line.as_mut_ptr(),
                crow.min(pitch - cx / 2 * 2 * px),
            );
        }
    }
}

fn read_format(r: &IMFSourceReader, native: &IMFMediaType) -> Result<Format> {
    // SAFETY: attribute reads; GetBlob gets a buffer of exactly the blob's size.
    unsafe {
        let cur = r.GetCurrentMediaType(FIRST_VIDEO)?;
        let (bw, bh) = unpack(cur.GetUINT64(&MF_MT_FRAME_SIZE)?);
        let (mut w, mut h, mut x, mut y) = (bw, bh, 0, 0);
        for t in [&cur, native] {
            let mut area = MFVideoArea::default();
            let bytes = std::slice::from_raw_parts_mut(
                &mut area as *mut MFVideoArea as *mut u8,
                std::mem::size_of::<MFVideoArea>(),
            );
            if t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None)
                .is_ok()
                && area.Area.cx > 0
                && area.Area.cy > 0
            {
                x = (area.OffsetX.value.max(0) as u32).min(bw - 1);
                y = (area.OffsetY.value.max(0) as u32).min(bh - 1);
                w = (area.Area.cx as u32).min(bw - x);
                h = (area.Area.cy as u32).min(bh - y);
                break;
            }
        }
        let get = |k: &GUID| cur.GetUINT32(k).or_else(|_| native.GetUINT32(k)).ok();
        let get64 = |k: &GUID| {
            cur.GetUINT64(k)
                .or_else(|_| native.GetUINT64(k))
                .ok()
                .map(unpack)
                .filter(|(a, b)| *a > 0 && *b > 0)
        };
        let par = get64(&MF_MT_PIXEL_ASPECT_RATIO).unwrap_or((1, 1));
        let fr = get64(&MF_MT_FRAME_RATE).unwrap_or((30, 1));
        let m = get(&MF_MT_YUV_MATRIX).map(|v| MFVideoTransferMatrix(v as i32));
        let matrix = if m == Some(MFVideoTransferMatrix_BT709) {
            Matrix::Bt709
        } else if m == Some(MFVideoTransferMatrix_BT601) {
            Matrix::Bt601
        } else if m == Some(MFVideoTransferMatrix_BT2020_10)
            || m == Some(MFVideoTransferMatrix_BT2020_12)
        {
            Matrix::Bt2020
        } else if h < 720 && w < 1280 {
            // no information: small pictures are usually BT.601
            Matrix::Bt601
        } else {
            Matrix::Bt709
        };
        let transfer = match get(&MF_MT_TRANSFER_FUNCTION) {
            Some(15) => Transfer::Pq,
            Some(16) => Transfer::Hlg,
            _ => Transfer::Sdr,
        };
        // the attribute says how far the picture is turned counter-clockwise
        let turns = match native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) {
            90 => 1,
            180 => 2,
            270 => 3,
            _ => 0,
        };
        Ok(Format {
            width: w,
            height: h,
            crop_x: x,
            crop_y: y,
            buf_height: bh,
            ten_bit: cur.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_P010,
            turns,
            pixel_aspect: par.0 as f32 / par.1 as f32,
            matrix,
            full_range: get(&MF_MT_VIDEO_NOMINAL_RANGE) == Some(MFNominalRange_0_255.0 as u32),
            transfer,
            fps: (fr.0 as f64 / fr.1 as f64).clamp(1.0, 1000.0),
        })
    }
}

fn codec_name(g: &GUID) -> String {
    let cc = g.data1.to_le_bytes();
    let known = [
        (MFVideoFormat_H264, "H.264"),
        (MFVideoFormat_HEVC, "HEVC"),
        (MFVideoFormat_AV1, "AV1"),
        (MFVideoFormat_VP90, "VP9"),
        (MFVideoFormat_VP80, "VP8"),
        (MFVideoFormat_MPEG2, "MPEG-2"),
        (MFVideoFormat_MP4V, "MPEG-4"),
        (MFVideoFormat_WMV3, "WMV"),
        (MFVideoFormat_MJPG, "Motion JPEG"),
    ];
    if let Some((_, n)) = known.iter().find(|(k, _)| k == g) {
        return (*n).into();
    }
    if cc.iter().all(|c| c.is_ascii_graphic()) {
        String::from_utf8_lossy(&cc).into_owned()
    } else {
        "unknown".into()
    }
}

/// Apple Lossless as the MP4 reader of Windows names it.
const ALAC_MP4: GUID = GUID::from_u128(0x616c6163_767a_494d_b478_f29d25dc9037);

/// For example `MP3, 44.1 kHz, stereo`.
fn sound_name(t: &IMFMediaType) -> String {
    let known = [
        (MFAudioFormat_MP3, "MP3"),
        (MFAudioFormat_AAC, "AAC"),
        (MFAudioFormat_FLAC, "FLAC"),
        (MFAudioFormat_ALAC, "ALAC"),
        (ALAC_MP4, "ALAC"),
        (MFAudioFormat_PCM, "PCM"),
        (MFAudioFormat_Float, "PCM"),
        (MFAudioFormat_Opus, "Opus"),
        (MFAudioFormat_Vorbis, "Vorbis"),
        (MFAudioFormat_WMAudioV8, "WMA"),
        (MFAudioFormat_WMAudioV9, "WMA Pro"),
        (MFAudioFormat_WMAudio_Lossless, "WMA Lossless"),
    ];
    // SAFETY: attribute reads.
    let (kind, rate, ch) = unsafe {
        (
            t.GetGUID(&MF_MT_SUBTYPE).unwrap_or_default(),
            t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0),
            t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0),
        )
    };
    let mut s = known
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("other", |k| k.1)
        .to_string();
    if rate > 0 {
        s += &format!(", {} kHz", rate as f64 / 1000.0);
    }
    s += &match ch {
        0 => String::new(),
        1 => ", mono".into(),
        2 => ", stereo".into(),
        n => format!(", {n} channels"),
    };
    s
}

/// Reads one sound track as interleaved 48 kHz stereo floats.
pub struct AudioReader {
    reader: RefCell<IMFSourceReader>,
    path: PathBuf,
    /// What the decoder is asked for: rate and channels, None as in the file.
    to: Option<(u32, u32)>,
    /// Nothing was read since opening.
    fresh: Cell<bool>,
    /// See [`AudioReader::jump`].
    reopen: bool,
    stream: u32,
    /// Length of the file in 100 ns, 0 if unknown.
    pub duration: i64,
    pub codec: String,
    pub rate: u32,
    pub channels: usize,
    /// Time of the first sample, for files that do not count from 0 (TS): their
    /// jumps do.
    offset: i64,
    /// One channel that the decoder delivers twice; only one is passed on.
    doubled: bool,
    /// Only for FLAC files: the undecoded file, to find the true time after a jump.
    flac: Option<(IMFSourceReader, crate::flac::Info)>,
    /// True time of the next block, once after a jump.
    truth: Cell<Option<i64>>,
    /// Added to the times of the decoder until the next jump.
    shift: Cell<i64>,
}

/// Windows starts a FLAC file at the frame after the wanted time: jump that much
/// earlier (100 ns).
const EARLIER: i64 = 3_000_000;

/// Whether the file has a video track, readable or not.
pub fn has_video(path: &Path) -> Result<bool> {
    init_thread()?;
    let r = open_reader(path, None, false)?;
    // SAFETY: only asks for a media type.
    Ok(unsafe { r.GetNativeMediaType(FIRST_VIDEO, 0) }.is_ok())
}

/// Names of the sound tracks of a file, in file order.
pub fn audio_tracks(path: &Path) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let Ok(r) = init_thread().and_then(|_| open_reader(path, None, false)) else {
        return out;
    };
    // SAFETY: attribute reads; stream numbers are tried until one does not exist.
    unsafe {
        for i in 0.. {
            let Ok(t) = r.GetNativeMediaType(i, 0) else {
                break;
            };
            if t.GetGUID(&MF_MT_MAJOR_TYPE).ok() != Some(MFMediaType_Audio) {
                continue;
            }
            let lang = r
                .GetPresentationAttribute(i, &MF_SD_LANGUAGE)
                .map(|v| v.to_string())
                .unwrap_or_default();
            let ch = t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0);
            let mut name = format!("Track {}", out.len() + 1);
            if !lang.is_empty() && lang != "und" {
                name += &format!(" ({lang})");
            }
            name += &match ch {
                0 => String::new(),
                1 => ", mono".into(),
                2 => ", stereo".into(),
                n => format!(", {n} channels"),
            };
            out.push((i, name));
        }
    }
    out
}

/// A reader for one sound track with its codec and the channels in the file.
fn open_sound(
    path: &Path,
    stream: u32,
    to: Option<(u32, u32)>,
) -> Result<(IMFSourceReader, String, u32)> {
    let reader = open_reader(path, None, true)?;
    // SAFETY: media type calls on the selected stream.
    unsafe {
        let native = reader
            .GetNativeMediaType(stream, 0)
            .context("this file has no sound")?;
        reader.SetStreamSelection(stream, true)?;
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32)?;
        if let Some((rate, channels)) = to {
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels)?;
        }
        reader
            .SetCurrentMediaType(stream, None, &t)
            .context("Windows has no decoder for the sound")?;
        let stored = native.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0);
        Ok((reader, sound_name(&native), stored))
    }
}

/// A second reader for the bytes of a FLAC file, None for anything else.
fn undecoded_flac(path: &Path, stream: u32) -> Option<(IMFSourceReader, crate::flac::Info)> {
    let mut head = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
        .ok()?;
    if &head != b"fLaC" {
        return None;
    }
    let r = open_reader(path, None, false).ok()?;
    // SAFETY: media type calls on the selected stream.
    unsafe {
        let t = r.GetNativeMediaType(stream, 0).ok()?;
        r.SetStreamSelection(stream, true).ok()?;
        r.SetCurrentMediaType(stream, None, &t).ok()?;
    }
    let info = crate::flac::Info::read(&undecoded(&r, stream).ok()??)?;
    Some((r, info))
}

/// The next bytes of the file.
fn undecoded(r: &IMFSourceReader, stream: u32) -> Result<Option<Vec<u8>>> {
    // SAFETY: the buffer is locked while its bytes are copied.
    unsafe {
        let (mut flags, mut sample) = (0u32, None);
        r.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
        let Some(sample) = sample else {
            return Ok(None);
        };
        let buf = sample.ConvertToContiguousBuffer()?;
        let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
        buf.Lock(&mut p, None, Some(&mut len))?;
        let out = std::slice::from_raw_parts(p, len as usize).to_vec();
        buf.Unlock()?;
        Ok(Some(out))
    }
}

impl AudioReader {
    /// Opens the first sound track.
    pub fn open_first(path: &Path) -> Result<AudioReader> {
        Self::open(path, FIRST_AUDIO)
    }

    pub fn open(path: &Path, stream: u32) -> Result<AudioReader> {
        Self::open_as(path, stream, Some((RATE, CHANNELS as u32)))
    }

    /// Rate and channels stay as in the file, for measuring. Without `stream` the
    /// first track.
    pub fn open_unchanged(path: &Path, stream: Option<u32>) -> Result<AudioReader> {
        Self::open_as(path, stream.unwrap_or(FIRST_AUDIO), None)
    }

    fn open_as(path: &Path, stream: u32, to: Option<(u32, u32)>) -> Result<AudioReader> {
        init_thread()?;
        let (reader, codec, stored) = open_sound(path, stream, to)?;
        // SAFETY: attribute reads of the current media type.
        let (rate, channels) = unsafe {
            let now = reader.GetCurrentMediaType(stream)?;
            (
                now.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
                now.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize,
            )
        };
        let mut r = AudioReader {
            duration: duration_of(&reader),
            reader: RefCell::new(reader),
            path: path.to_path_buf(),
            to,
            fresh: Cell::new(true),
            // these never hung in the test and jump well
            reopen: !["m4a", "mp4", "mov", "wav", "flac"]
                .iter()
                .any(|e| path.extension().is_some_and(|x| x.eq_ignore_ascii_case(e))),
            stream,
            codec,
            rate,
            channels,
            offset: 0,
            doubled: false,
            flac: undecoded_flac(path, stream),
            truth: Cell::new(None),
            shift: Cell::new(0),
        };
        let first = r.next()?;
        if let Some((t, _)) = &first {
            if *t > (0.25 * TICKS) as i64 {
                r.offset = *t;
            }
        }
        if to.is_none() && stored == 1 && channels == 2 {
            // some decoders make two channels out of one, others find a real second
            // one: look at the first two seconds
            let mut block = first;
            let mut seen = 0;
            r.doubled = true;
            while let Some((_, s)) = block {
                r.doubled &= s.as_chunks::<2>().0.iter().all(|p| p[0] == p[1]);
                seen += s.len() / 2;
                if !r.doubled || seen >= 2 * rate as usize {
                    break;
                }
                block = r.next_as_decoded()?;
            }
            if r.doubled {
                r.channels = 1;
            }
        }
        r.seek(r.offset)?;
        Ok(r)
    }

    pub fn seek(&self, time: i64) -> Result<()> {
        self.shift.set(0);
        self.truth.set(None);
        let Some((raw, info)) = &self.flac else {
            return self.jump(time - self.offset);
        };
        let time = (time - EARLIER).max(0);
        self.jump(time)?;
        if time > 0 {
            seek(raw, time)?;
            let mut d = Vec::new();
            // frames are smaller than this
            while d.len() < 1 << 20 {
                let Some(more) = undecoded(raw, self.stream)? else {
                    break;
                };
                d.extend(more);
                if let Some(t) = info.first_frame(&d) {
                    self.truth.set(Some((t * TICKS).round() as i64));
                    break;
                }
            }
        }
        Ok(())
    }

    /// Now and then Windows never returns from reading after a jump in MP3, AAC,
    /// WMA and TS files. It does not happen on a reader that was not read yet, so
    /// those files are opened again, which takes about 10 ms.
    fn jump(&self, time: i64) -> Result<()> {
        if self.reopen && !self.fresh.get() {
            let (new, ..) = open_sound(&self.path, self.stream, self.to)?;
            *self.reader.borrow_mut() = new;
            self.fresh.set(true);
        }
        seek(&self.reader.borrow(), time)
    }

    /// Next block: start time and samples, None at the end.
    pub fn next(&self) -> Result<Option<(i64, Vec<f32>)>> {
        let mut block = self.next_as_decoded()?;
        if let Some((t, _)) = &mut block {
            if let Some(truth) = self.truth.take() {
                self.shift.set(truth - *t);
            }
            *t += self.shift.get();
        }
        if let Some((_, s)) = block.as_mut().filter(|_| self.doubled) {
            *s = s.iter().step_by(2).copied().collect();
        }
        Ok(block)
    }

    fn next_as_decoded(&self) -> Result<Option<(i64, Vec<f32>)>> {
        self.fresh.set(false);
        // SAFETY: the buffer is locked while its samples are copied.
        unsafe {
            loop {
                let (mut flags, mut time) = (0u32, 0i64);
                let mut sample: Option<IMFSample> = None;
                self.reader.borrow().ReadSample(
                    self.stream,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut time),
                    Some(&mut sample),
                )?;
                if let Some(sample) = sample {
                    let buf = sample.ConvertToContiguousBuffer()?;
                    let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
                    buf.Lock(&mut p, None, Some(&mut len))?;
                    let mut out = vec![0f32; len as usize / 4];
                    std::ptr::copy_nonoverlapping(p, out.as_mut_ptr() as *mut u8, out.len() * 4);
                    buf.Unlock()?;
                    return Ok(Some((time, out)));
                }
                if flags & EOS != 0 {
                    return Ok(None);
                }
            }
        }
    }
}
