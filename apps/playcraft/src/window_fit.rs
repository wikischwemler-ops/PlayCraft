//! Keeps the program window completely on the display: when it opens, after a move to
//! another display and when resolution, scaling or taskbar change. The contents are
//! scaled in proportion to the display.

use eframe::egui;
use std::sync::atomic::{AtomicIsize, AtomicU8, Ordering};
use std::sync::OnceLock;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GetCursorPos, GetWindowLongPtrW, GetWindowRect, IsIconic, IsZoomed,
    SetWindowLongPtrW, SetWindowPos, GWLP_WNDPROC, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_EXITSIZEMOVE, WM_SETTINGCHANGE, WNDPROC,
};

/// Largest share of the work area the window takes: a margin stays visible on every side.
const SHARE: f32 = 0.94;
const MIN_ZOOM: f32 = 0.75;
const MAX_ZOOM: f32 = 1.4;

/// Size of the window on a display with room enough; the contents were laid out for it.
pub const SIZE: [f32; 2] = [1180.0, 760.0];
/// Smallest size of the window; the title bar comes on top.
pub const LEAST_SIZE: [f32; 2] = [480.0, 320.0];

/// Rectangle in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Scale of the contents for a work area (display without the taskbar), limited so that
/// text stays readable. `scale` is the scaling of Windows: 1.5 = 150 %.
fn zoom(work: Area, scale: f32, design: [f32; 2]) -> f32 {
    let fit = (work.w as f32 / scale / design[0]).min(work.h as f32 / scale / design[1]) * SHARE;
    // Large displays grow at half the rate: they should also show more, not only larger text.
    let fit = if fit > 1.0 {
        1.0 + (fit - 1.0) / 2.0
    } else {
        fit
    };
    (fit.clamp(MIN_ZOOM, MAX_ZOOM) * 100.0).round() / 100.0
}

/// Place of a window that opens: centred, with a margin on every side.
fn start(work: Area, scale: f32, design: [f32; 2]) -> Area {
    let k = zoom(work, scale, design) * scale;
    let w = (design[0] * k).min(work.w as f32 * SHARE) as i32;
    let h = (design[1] * k).min(work.h as f32 * SHARE) as i32;
    Area {
        x: work.x + (work.w - w) / 2,
        y: work.y + (work.h - h) / 2,
        w,
        h,
    }
}

/// Shrinks and moves a window only as far as needed to lie completely in the work area.
fn inside(window: Area, work: Area) -> Area {
    let (w, h) = (window.w.min(work.w), window.h.min(work.h));
    Area {
        x: window.x.clamp(work.x, work.x + work.w - w),
        y: window.y.clamp(work.y, work.y + work.h - h),
        w,
        h,
    }
}

/// The display or its scaling changed.
const DISPLAY: u8 = 1;
/// The user has finished moving the window.
const MOVED: u8 = 2;
static EVENTS: AtomicU8 = AtomicU8::new(0);
static ORIGINAL: AtomicIsize = AtomicIsize::new(0);
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Notes the messages that egui does not pass on, then lets the window handle them.
unsafe extern "system" fn hook(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let event = match msg {
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => DISPLAY,
        WM_EXITSIZEMOVE => MOVED,
        _ => 0,
    };
    // SAFETY: ORIGINAL holds the window procedure this one replaced (see `ScreenFit::new`).
    let result = unsafe {
        let original = std::mem::transmute::<isize, WNDPROC>(ORIGINAL.load(Ordering::Acquire));
        CallWindowProcW(original, hwnd, msg, w, l)
    };
    if event != 0 {
        EVENTS.fetch_or(event, Ordering::AcqRel);
        if let Some(ctx) = CTX.get() {
            ctx.request_repaint();
        }
    }
    result
}

pub struct ScreenFit {
    hwnd: isize,
    monitor: isize,
    zoom: f32,
}

impl ScreenFit {
    /// Places the window that is about to appear.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<ScreenFit> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let hwnd = match cc.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(h) => h.hwnd.get(),
            _ => return None,
        };
        let mut mouse = POINT::default();
        // SAFETY: plain calls with our own living window and a structure of ours.
        let monitor = unsafe {
            let _ = GetCursorPos(&mut mouse);
            MonitorFromPoint(mouse, MONITOR_DEFAULTTONEAREST).0 as isize
        };
        let work = work_area(monitor)?;
        // On the target display first, so that its scaling applies.
        // SAFETY: our own living window.
        let _ = unsafe {
            SetWindowPos(
                HWND(hwnd as *mut _),
                HWND::default(),
                work.x,
                work.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        let mut fit = ScreenFit {
            hwnd,
            monitor,
            zoom: 1.0,
        };
        fit.set_zoom(&cc.egui_ctx, work);
        fit.place(start(work, fit.scale(), SIZE));
        if CTX.set(cc.egui_ctx.clone()).is_ok() {
            // SAFETY: called on the thread of the window, before its first frame; `hook` passes every message on.
            unsafe {
                ORIGINAL.store(
                    GetWindowLongPtrW(HWND(hwnd as *mut _), GWLP_WNDPROC),
                    Ordering::Release,
                );
                SetWindowLongPtrW(HWND(hwnd as *mut _), GWLP_WNDPROC, hook as *const () as isize);
            }
        }
        Some(fit)
    }

    /// Call in every frame; does something only after a change of the display.
    pub fn update(&mut self, ctx: &egui::Context) {
        let events = EVENTS.load(Ordering::Acquire);
        if events == 0 {
            return;
        }
        let hwnd = HWND(self.hwnd as *mut _);
        // SAFETY: plain queries of our own living window.
        let (minimized, maximized, dragging, monitor) = unsafe {
            (
                IsIconic(hwnd).as_bool(),
                IsZoomed(hwnd).as_bool(),
                GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0,
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST).0 as isize,
            )
        };
        if minimized {
            return;
        }
        let other = monitor != self.monitor;
        if dragging && other && !maximized {
            // Still being dragged to the other display; the end of the move is reported, too.
            return;
        }
        EVENTS.fetch_and(!events, Ordering::AcqRel);
        if events & DISPLAY == 0 && !other {
            return;
        }
        let Some(work) = work_area(monitor) else {
            return;
        };
        self.monitor = monitor;
        self.set_zoom(ctx, work);
        let mut r = RECT::default();
        // SAFETY: our own living window and a structure of ours.
        if !maximized && unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() {
            let now = area(r);
            let fitting = inside(now, work);
            if fitting != now {
                self.place(fitting);
            }
        }
    }

    /// Checks the place again after the size commands of this frame have been carried out.
    pub fn check_soon(&self, ctx: &egui::Context) {
        EVENTS.fetch_or(DISPLAY, Ordering::AcqRel);
        ctx.request_repaint();
    }

    /// Only when the value for the display changes: Ctrl + and Ctrl - of the user stay in force.
    fn set_zoom(&mut self, ctx: &egui::Context, work: Area) {
        let z = zoom(work, self.scale(), SIZE);
        if z != self.zoom {
            self.zoom = z;
            ctx.set_zoom_factor(z);
        }
    }

    fn scale(&self) -> f32 {
        // SAFETY: our own living window.
        unsafe { GetDpiForWindow(HWND(self.hwnd as *mut _)) }.max(96) as f32 / 96.0
    }

    fn place(&self, a: Area) {
        // SAFETY: our own living window.
        let _ = unsafe {
            SetWindowPos(
                HWND(self.hwnd as *mut _),
                HWND::default(),
                a.x,
                a.y,
                a.w,
                a.h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }
}

fn area(r: RECT) -> Area {
    Area {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    }
}

fn work_area(monitor: isize) -> Option<Area> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure is ours and carries its size; an unknown display makes the call fail.
    unsafe { GetMonitorInfoW(HMONITOR(monitor as *mut _), &mut info) }
        .as_bool()
        .then(|| area(info.rcWork))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Common displays without the taskbar, and the scaling of Windows.
    const DISPLAYS: [(&str, i32, i32, f32); 13] = [
        ("13 inch, 1920x1080, 150 %", 1920, 1008, 1.5),
        ("13 inch, 1920x1200, 150 %", 1920, 1128, 1.5),
        ("13 inch, 2560x1600, 200 %", 2560, 1504, 2.0),
        ("13 inch, 1366x768, 100 %", 1366, 720, 1.0),
        ("14 inch, 1920x1080, 175 %", 1920, 996, 1.75),
        ("16 inch, 2560x1600, 150 %", 2560, 1528, 1.5),
        ("19 inch, 1280x1024, 100 %", 1280, 976, 1.0),
        ("19 inch, 1440x900, 100 %", 1440, 852, 1.0),
        ("24 inch, 1920x1080, 100 %", 1920, 1032, 1.0),
        ("27 inch, 2560x1440, 100 %", 2560, 1392, 1.0),
        ("27 inch, 3840x2160, 150 %", 3840, 2088, 1.5),
        ("very small, 1024x600, 100 %", 1024, 552, 1.0),
        ("portrait, 1080x1920, 100 %", 1080, 1872, 1.0),
    ];

    #[test]
    fn opens_completely_on_every_display() {
        for (name, w, h, scale) in DISPLAYS {
            // The second display lies to the left of and above the first.
            for work in [
                Area { x: 0, y: 0, w, h },
                Area {
                    x: -w,
                    y: -200,
                    w,
                    h,
                },
            ] {
                let a = start(work, scale, SIZE);
                assert!(
                    a.x > work.x
                        && a.y > work.y
                        && a.x + a.w < work.x + w
                        && a.y + a.h < work.y + h,
                    "{name}: {a:?} in {work:?}"
                );
                assert!(
                    (MIN_ZOOM..=MAX_ZOOM).contains(&zoom(work, scale, SIZE)),
                    "{name}"
                );
                assert!(
                    LEAST_SIZE[0] * scale <= w as f32 && (LEAST_SIZE[1] + 32.0) * scale <= h as f32,
                    "{name}: smallest size too large"
                );
            }
        }
    }

    #[test]
    fn contents_grow_with_the_display() {
        let z = |w, h, scale| zoom(Area { x: 0, y: 0, w, h }, scale, SIZE);
        let (laptop, desktop, large) = (z(1920, 1008, 1.5), z(1920, 1032, 1.0), z(2560, 1392, 1.0));
        assert!(
            laptop < desktop && desktop < large,
            "{laptop} {desktop} {large}"
        );
    }

    #[test]
    fn comes_back_after_a_display_change() {
        let work = Area {
            x: 0,
            y: 0,
            w: 1920,
            h: 1008,
        };
        assert_eq!(
            inside(
                Area {
                    x: 2100,
                    y: -300,
                    w: 2400,
                    h: 1300
                },
                work
            ),
            work
        );
        assert_eq!(
            inside(
                Area {
                    x: 1700,
                    y: 900,
                    w: 800,
                    h: 600
                },
                work
            ),
            Area {
                x: 1120,
                y: 408,
                w: 800,
                h: 600
            }
        );
        let fits = Area {
            x: 100,
            y: 100,
            w: 800,
            h: 600,
        };
        assert_eq!(inside(fits, work), fits);
    }
}
