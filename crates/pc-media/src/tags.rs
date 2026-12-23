//! Title, artist and cover of a song, asked from Windows. It knows the tags of
//! every format it plays, so PlayCraft needs no parsers of its own.

use crate::reader::TICKS;
use anyhow::{bail, Context, Result};
use std::path::Path;
use windows::core::{Interface, GUID, HSTRING, PROPVARIANT};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IStream, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Variant::VT_STREAM;
use windows::Win32::UI::Shell::PropertiesSystem::{
    IPropertyStore, SHGetPropertyStoreFromParsingName, GPS_BESTEFFORT, PROPERTYKEY,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Length in seconds, 0 if unknown.
    pub seconds: f64,
}

/// Square or not, 4 bytes per point: red, green, blue, alpha.
pub struct Cover {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Larger pictures are cut off, and then not shown.
const MAX_PICTURE: usize = 32 << 20;

/// Once per thread that calls the functions below.
pub fn init_thread() {
    // SAFETY: plain initialisation of COM for this thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

const fn key(a: u32, b: u16, c: u16, d: [u8; 8], pid: u32) -> PROPERTYKEY {
    PROPERTYKEY {
        fmtid: GUID::from_values(a, b, c, d),
        pid,
    }
}

const SUMMARY: (u32, u16, u16, [u8; 8]) = (
    0xF29F85E0,
    0x4FF9,
    0x1068,
    [0xAB, 0x91, 0x08, 0x00, 0x2B, 0x27, 0xB3, 0xD9],
);
const MUSIC: (u32, u16, u16, [u8; 8]) = (
    0x56A3372E,
    0xCE9C,
    0x11D2,
    [0x9F, 0x0E, 0x00, 0x60, 0x97, 0xC6, 0x86, 0xF6],
);
const AUDIO: (u32, u16, u16, [u8; 8]) = (
    0x64440490,
    0x4C8B,
    0x11D1,
    [0x8B, 0x70, 0x08, 0x00, 0x36, 0xB1, 0x1A, 0x03],
);
const TITLE: PROPERTYKEY = key(SUMMARY.0, SUMMARY.1, SUMMARY.2, SUMMARY.3, 2);
const ARTIST: PROPERTYKEY = key(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 2);
const PICTURE: PROPERTYKEY = key(SUMMARY.0, SUMMARY.1, SUMMARY.2, SUMMARY.3, 27);
const ALBUM: PROPERTYKEY = key(MUSIC.0, MUSIC.1, MUSIC.2, MUSIC.3, 4);
const LENGTH: PROPERTYKEY = key(AUDIO.0, AUDIO.1, AUDIO.2, AUDIO.3, 3);

/// Explorer's functions want full paths with backslashes.
fn name(path: &Path) -> HSTRING {
    let p = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    HSTRING::from(p.as_os_str())
}

pub fn read(path: &Path) -> Result<Tags> {
    // SAFETY: COM calls with valid arguments; the values free themselves.
    unsafe {
        let store: IPropertyStore =
            SHGetPropertyStoreFromParsingName(&name(path), None, GPS_BESTEFFORT)?;
        let text = |k: &PROPERTYKEY| {
            store
                .GetValue(k)
                .map(|v| v.to_string().trim().to_string())
                .unwrap_or_default()
        };
        Ok(Tags {
            title: text(&TITLE),
            artist: text(&ARTIST),
            album: text(&ALBUM),
            seconds: store
                .GetValue(&LENGTH)
                .ok()
                .and_then(|v| u64::try_from(&v).ok())
                .map_or(0.0, |v| v as f64 / TICKS),
        })
    }
}

/// The picture stored in the song, made smaller if it is wider than `size`.
pub fn cover(path: &Path, size: u32) -> Result<Cover> {
    // SAFETY: COM calls with valid arguments; the stream pointer is read only from
    // a value that says it holds a stream, and gets a reference of its own.
    unsafe {
        let store: IPropertyStore =
            SHGetPropertyStoreFromParsingName(&name(path), None, GPS_BESTEFFORT)?;
        let v = store.GetValue(&PICTURE)?;
        let raw = &v as *const PROPVARIANT as *const u8;
        if *(raw as *const u16) != VT_STREAM.0 {
            bail!("no picture");
        }
        let p = *(raw.add(8) as *const *mut core::ffi::c_void);
        let stream = IStream::from_raw_borrowed(&p)
            .context("no picture")?
            .clone();
        let mut data = Vec::new();
        let mut part = vec![0u8; 64 << 10];
        while data.len() < MAX_PICTURE {
            let mut n = 0;
            stream
                .Read(part.as_mut_ptr() as *mut _, part.len() as u32, Some(&mut n))
                .ok()?;
            if n == 0 {
                break;
            }
            data.extend_from_slice(&part[..n as usize]);
        }
        decode(picture_start(&data), size)
    }
}

/// A picture file, made smaller like [`cover`].
pub fn picture(path: &Path, size: u32) -> Result<Cover> {
    if std::fs::metadata(path)?.len() > MAX_PICTURE as u64 {
        bail!("too large");
    }
    decode(&std::fs::read(path)?, size)
}

/// For MP3 files Windows can leave a rest of the picture's description in front.
fn picture_start(data: &[u8]) -> &[u8] {
    let starts: [&[u8]; 2] = [&[0xff, 0xd8, 0xff], b"\x89PNG\r\n"];
    (0..data.len().min(600))
        .find(|i| starts.iter().any(|s| data[*i..].starts_with(s)))
        .map_or(data, |i| &data[i..])
}

/// Decodes with the picture codecs of Windows.
fn decode(data: &[u8], size: u32) -> Result<Cover> {
    // SAFETY: COM calls; `data` outlives the stream that reads it, and the buffer
    // has exactly the size that is asked for.
    unsafe {
        let f: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = f.CreateStream()?;
        stream.InitializeFromMemory(data)?;
        let frame = f
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || w > 20_000 || h > 20_000 {
            bail!("no picture");
        }
        let k = (size as f32 / w.max(h) as f32).min(1.0);
        let small = |v: u32| ((v as f32 * k) as u32).max(1);
        let (w, h) = (small(w), small(h));
        let scaler = f.CreateBitmapScaler()?;
        scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
        let conv = f.CreateFormatConverter()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut rgba = vec![0u8; w as usize * h as usize * 4];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut rgba)?;
        Ok(Cover {
            width: w as usize,
            height: h as usize,
            rgba,
        })
    }
}
