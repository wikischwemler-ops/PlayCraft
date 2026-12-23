//! Starts a program (an installer) so that its first window is shown on top.
//!
//! A program started from a background thread, or by an app that quits right
//! after, often opens its window behind other windows. Setup programs such as
//! Inno Setup also run their wizard in a second process (`*.tmp`). So: allow
//! any process to take the foreground, start the program, wait for a new
//! window of it (or of its `.tmp` helper) and lift that window to the top.

use std::path::Path;
use std::time::{Duration, Instant};

/// Starts `path` and brings its first window to the front (waits up to
/// `wait` for it). The program keeps running if no window appears.
#[cfg(windows)]
pub fn start_in_front(path: &Path, wait: Duration) -> std::io::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
    let before = imp::top_windows();
    // SAFETY: simple Win32 call; failure only means Windows decides alone.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    let child = std::process::Command::new(path).spawn()?;
    let exe = path.to_path_buf();
    let t0 = Instant::now();
    while t0.elapsed() < wait {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(h) = imp::top_windows()
            .into_iter()
            .filter(|h| !before.contains(h))
            .find(|&h| imp::belongs(h, child.id(), &exe))
        {
            imp::lift(h);
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn start_in_front(path: &Path, _wait: Duration) -> std::io::Result<()> {
    std::process::Command::new(path).spawn().map(|_| ())
}

#[cfg(windows)]
mod imp {
    use std::path::Path;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetWindow, GetWindowRect, GetWindowTextLengthW,
        GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow,
        GW_OWNER, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOW,
    };

    /// Visible top-level windows without owner, with a title and a real size
    /// (setup programs also keep empty helper windows of size 0), as numbers.
    pub fn top_windows() -> Vec<isize> {
        unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
            // SAFETY: lp is the &mut Vec passed below, alive during EnumWindows.
            unsafe {
                let out = &mut *(lp.0 as *mut Vec<isize>);
                let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.0.is_null());
                let mut r = RECT::default();
                let sized = GetWindowRect(hwnd, &mut r).is_ok()
                    && r.right - r.left >= 50
                    && r.bottom - r.top >= 50;
                if IsWindowVisible(hwnd).as_bool()
                    && !owned
                    && sized
                    && GetWindowTextLengthW(hwnd) > 0
                {
                    out.push(hwnd.0 as isize);
                }
            }
            BOOL(1)
        }
        let mut out: Vec<isize> = Vec::new();
        // SAFETY: the callback only writes into `out`.
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut out as *mut Vec<isize> as isize));
        }
        out
    }

    fn image_of(pid: u32) -> Option<String> {
        // SAFETY: handle is closed below; buffer length is passed.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let r = QueryFullProcessImageNameW(
                h,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(h);
            r.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    /// The window comes from the started program or its setup helper (`.tmp`).
    pub fn belongs(h: isize, child_pid: u32, exe: &Path) -> bool {
        let mut pid = 0u32;
        // SAFETY: plain window query.
        unsafe {
            GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid));
        }
        if pid == child_pid {
            return true;
        }
        let Some(img) = image_of(pid) else {
            return false;
        };
        let img = img.to_ascii_lowercase();
        let stem = exe
            .file_stem()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        img.ends_with(".tmp") || (!stem.is_empty() && img.contains(&stem))
    }

    /// Shows the window on top of all others and gives it the keyboard.
    pub fn lift(h: isize) {
        let hwnd = HWND(h as *mut _);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
        // SAFETY: plain window calls on a window that exists.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            // briefly topmost puts it above everything, then back to normal
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
            let _ = SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}
