//! Windows: media keys and system media controls, display standby, Explorer.

use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use windows::core::HSTRING;
use windows::Foundation::TypedEventHandler;
use windows::Media::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

/// Keeps the display on while a video plays.
pub fn keep_awake(on: bool) {
    let f = if on {
        ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: plain call that sets a flag of this thread.
    unsafe {
        SetThreadExecutionState(f);
    }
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

    pub fn update(&self, title: Option<&str>, playing: bool) {
        let _ = (|| -> windows::core::Result<()> {
            self.smtc.SetIsEnabled(title.is_some())?;
            self.smtc.SetPlaybackStatus(match (title, playing) {
                (None, _) => MediaPlaybackStatus::Closed,
                (_, true) => MediaPlaybackStatus::Playing,
                _ => MediaPlaybackStatus::Paused,
            })?;
            if let Some(t) = title {
                let d = self.smtc.DisplayUpdater()?;
                d.SetType(MediaPlaybackType::Video)?;
                d.VideoProperties()?.SetTitle(&HSTRING::from(t))?;
                d.Update()?;
            }
            Ok(())
        })();
    }
}
