//! Zoom and position of the picture inside the window.

pub const MAX_ZOOM: f32 = 40.0;

/// `zoom` 1 fits the whole picture; `cx`, `cy` is the picture point (0..1) in
/// the middle of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub zoom: f32,
    pub cx: f32,
    pub cy: f32,
}

impl Default for View {
    fn default() -> Self {
        View {
            zoom: 1.0,
            cx: 0.5,
            cy: 0.5,
        }
    }
}

/// Rectangle as left, top, width, height.
pub type Area = (f32, f32, f32, f32);

impl View {
    pub fn is_reset(&self) -> bool {
        *self == View::default()
    }

    /// Scale from picture pixels to screen points.
    pub fn scale(&self, window: (f32, f32), picture: (f32, f32)) -> f32 {
        (window.0 / picture.0).min(window.1 / picture.1) * self.zoom
    }

    /// Where the whole picture lies relative to the window's top left corner.
    pub fn place(&self, window: (f32, f32), picture: (f32, f32)) -> Area {
        let k = self.scale(window, picture);
        let (w, h) = (picture.0 * k, picture.1 * k);
        (
            window.0 / 2.0 - self.cx * w,
            window.1 / 2.0 - self.cy * h,
            w,
            h,
        )
    }

    /// Zooms by `factor` and keeps the picture point under `at` in its place.
    pub fn zoom_at(
        &mut self,
        factor: f32,
        at: (f32, f32),
        window: (f32, f32),
        picture: (f32, f32),
    ) {
        let (x, y, w, h) = self.place(window, picture);
        let (u, v) = ((at.0 - x) / w, (at.1 - y) / h);
        self.zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        let k = self.scale(window, picture);
        self.cx = u + (window.0 / 2.0 - at.0) / (picture.0 * k);
        self.cy = v + (window.1 / 2.0 - at.1) / (picture.1 * k);
        self.clamp(window, picture);
    }

    /// Moves the picture by screen points.
    pub fn pan(&mut self, dx: f32, dy: f32, window: (f32, f32), picture: (f32, f32)) {
        let k = self.scale(window, picture);
        self.cx -= dx / (picture.0 * k);
        self.cy -= dy / (picture.1 * k);
        self.clamp(window, picture);
    }

    /// Keeps the picture over the window; a side that fits is centred.
    pub fn clamp(&mut self, window: (f32, f32), picture: (f32, f32)) {
        // no room for a picture: nothing to place
        if window.0 < 1.0 || window.1 < 1.0 {
            return;
        }
        let k = self.scale(window, picture);
        let limit = |c: f32, win: f32, pic: f32| {
            let half = win / (2.0 * pic * k);
            if half >= 0.5 {
                0.5
            } else {
                c.clamp(half, 1.0 - half)
            }
        };
        self.cx = limit(self.cx, window.0, picture.0);
        self.cy = limit(self.cy, window.1, picture.1);
    }

    /// Zoom that fills the window without black bars.
    pub fn fill(window: (f32, f32), picture: (f32, f32)) -> View {
        let (a, b) = (window.0 / picture.0, window.1 / picture.1);
        View {
            zoom: (a.max(b) / a.min(b)).clamp(1.0, MAX_ZOOM),
            ..View::default()
        }
    }
}

/// The place in the stored picture (0..1 from its top left) that lies under `at`, for
/// a picture shown at `place` after clockwise quarter turns.
pub fn stored_point(place: Area, at: (f32, f32), turns: u8) -> Option<(f32, f32)> {
    let (x, y) = ((at.0 - place.0) / place.2, (at.1 - place.1) / place.3);
    if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
        return None;
    }
    Some(match turns % 4 {
        1 => (y, 1.0 - x),
        2 => (1.0 - x, 1.0 - y),
        3 => (1.0 - y, x),
        _ => (x, y),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIN: (f32, f32) = (1000.0, 500.0);
    const PIC: (f32, f32) = (1920.0, 1080.0);

    #[test]
    fn point_under_the_mouse_stays() {
        let mut v = View::default();
        v.zoom_at(3.0, (500.0, 250.0), WIN, PIC);
        let at = (430.0, 300.0);
        let uv = |v: &View| {
            let (x, y, w, h) = v.place(WIN, PIC);
            ((at.0 - x) / w, (at.1 - y) / h)
        };
        let a = uv(&v);
        v.zoom_at(1.25, at, WIN, PIC);
        let b = uv(&v);
        assert!(
            (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4,
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn zooming_out_resets() {
        let mut v = View::default();
        for _ in 0..10 {
            v.zoom_at(1.3, (900.0, 20.0), WIN, PIC);
        }
        for _ in 0..12 {
            v.zoom_at(1.0 / 1.3, (100.0, 400.0), WIN, PIC);
        }
        assert!(v.is_reset(), "{v:?}");
    }

    #[test]
    fn pan_stops_at_the_edge() {
        let mut v = View::default();
        v.zoom_at(4.0, (500.0, 250.0), WIN, PIC);
        v.pan(1e6, 1e6, WIN, PIC);
        let (x, y, ..) = v.place(WIN, PIC);
        assert!(x.abs() < 0.01 && y.abs() < 0.01);
    }

    #[test]
    fn fill_has_no_bars() {
        let v = View::fill(WIN, PIC);
        let (_, _, w, h) = v.place(WIN, PIC);
        assert!(w >= WIN.0 - 0.01 && h >= WIN.1 - 0.01);
    }

    #[test]
    fn stored_point_follows_the_turns() {
        // the top left of the stored picture goes clockwise around the corners
        let place = (10.0, 20.0, 100.0, 200.0);
        let corners = [(11.0, 21.0), (109.0, 21.0), (109.0, 219.0), (11.0, 219.0)];
        for (turns, at) in corners.into_iter().enumerate() {
            let (u, v) = stored_point(place, at, turns as u8).unwrap();
            assert!(u < 0.02 && v < 0.02, "{turns}: {u} {v}");
        }
        assert_eq!(stored_point(place, (9.0, 50.0), 0), None);
        assert_eq!(stored_point(place, (50.0, 221.0), 1), None);
    }

    #[test]
    fn no_room_is_no_crash() {
        let mut v = View::default();
        v.clamp((480.0, 0.0), (1920.0, 1080.0));
        v.clamp((0.0, -3.0), (1920.0, 1080.0));
        assert!(v.is_reset());
    }
}
