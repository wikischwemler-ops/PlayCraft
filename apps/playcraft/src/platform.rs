//! Windows: media keys and system media controls, display standby, Explorer.

use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;
use windows::core::{HSTRING, PCWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Media::*;
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

#[derive(Clone, Copy, PartialEq)]
pub enum Awake {
    No,
    /// Music: the computer stays on, the display may go off.
    Computer,
    /// A video needs both.
    Display,
}

/// Keeps the computer from falling asleep while something plays.
pub fn keep_awake(what: Awake) {
    let f = match what {
        Awake::No => ES_CONTINUOUS,
        Awake::Computer => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
        Awake::Display => ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED,
    };
    // SAFETY: plain call that sets a flag of this thread.
    unsafe {
        SetThreadExecutionState(f);
    }
}

/// Time between two pictures of the display the window is on.
pub fn display_period(hwnd: isize) -> Option<Duration> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: both structures are ours and carry their size.
    let ok = unsafe {
        let m = MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(m, &mut info.monitorInfo).as_bool()
            && EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
    };
    // 0 and 1 mean: whatever the hardware does
    (ok && mode.dmDisplayFrequency > 1)
        .then(|| Duration::from_secs_f64(1.0 / f64::from(mode.dmDisplayFrequency)))
}

/// Ends the program at once. Everything is saved by now; the normal way could
/// hang while Windows unloads the video driver.
pub fn end_process() {
    // SAFETY: ends only this process.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
}

/// Opens Explorer with the file selected.
pub fn show_in_folder(p: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", p.display()))
        .spawn();
}

/// What the media display shows for music besides the title.
#[derive(Clone, Default, PartialEq)]
pub struct Song {
    pub artist: String,
    pub album: String,
    pub cover: Option<RandomAccessStreamReference>,
}

/// The media keys and the media display of Windows.
pub struct MediaControls {
    smtc: SystemMediaTransportControls,
    pub keys: Receiver<SystemMediaTransportControlsButton>,
}

impl MediaControls {
    pub fn new(
        hwnd: isize,
        wake: impl Fn() + Send + 'static,
    ) -> windows::core::Result<MediaControls> {
        let interop: ISystemMediaTransportControlsInterop = windows::core::factory::<
            SystemMediaTransportControls,
            ISystemMediaTransportControlsInterop,
        >()?;
        // SAFETY: hwnd is our own living window.
        let smtc: SystemMediaTransportControls =
            unsafe { interop.GetForWindow(HWND(hwnd as *mut _))? };
        let (tx, keys) = channel();
        smtc.ButtonPressed(&TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(move |_, a| {
            if let Some(a) = a {
                let _ = tx.send(a.Button()?);
                wake();
            }
            Ok(())
        }))?;
        smtc.SetIsPlayEnabled(true)?;
        smtc.SetIsPauseEnabled(true)?;
        smtc.SetIsNextEnabled(true)?;
        smtc.SetIsPreviousEnabled(true)?;
        smtc.SetIsEnabled(false)?;
        Ok(MediaControls { smtc, keys })
    }

    pub fn update(&self, title: Option<&str>, song: Option<&Song>, playing: bool) {
        let _ = (|| -> windows::core::Result<()> {
            self.smtc.SetIsEnabled(title.is_some())?;
            self.smtc.SetPlaybackStatus(match (title, playing) {
                (None, _) => MediaPlaybackStatus::Closed,
                (_, true) => MediaPlaybackStatus::Playing,
                _ => MediaPlaybackStatus::Paused,
            })?;
            if let Some(t) = title {
                let d = self.smtc.DisplayUpdater()?;
                d.ClearAll()?;
                if let Some(s) = song {
                    d.SetType(MediaPlaybackType::Music)?;
                    let m = d.MusicProperties()?;
                    m.SetTitle(&HSTRING::from(t))?;
                    m.SetArtist(&HSTRING::from(&s.artist))?;
                    m.SetAlbumTitle(&HSTRING::from(&s.album))?;
                    if let Some(c) = &s.cover {
                        d.SetThumbnail(c)?;
                    }
                } else {
                    d.SetType(MediaPlaybackType::Video)?;
                    d.VideoProperties()?.SetTitle(&HSTRING::from(t))?;
                }
                d.Update()?;
            }
            Ok(())
        })();
    }
}
