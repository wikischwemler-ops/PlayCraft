//! The part of a scale that a zoomed graph shows, and round numbers for its labels.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub from: f64,
    pub to: f64,
}

impl Span {
    pub fn new(from: f64, to: f64) -> Span {
        Span { from, to }
    }

    pub fn len(&self) -> f64 {
        self.to - self.from
    }

    pub fn is_empty(&self) -> bool {
        self.len() <= 0.0
    }

    pub fn contains(&self, v: f64) -> bool {
        (self.from..=self.to).contains(&v)
    }

    /// Moved, not shortened, until it lies inside `all`.
    fn inside(self, all: Span) -> Span {
        let len = self.len().min(all.len());
        let from = self.from.min(all.to - len).max(all.from);
        Span::new(from, from + len)
    }

    /// `factor` above 1 shows less. The value `at` keeps its place on the screen.
    pub fn zoom(self, factor: f64, at: f64, all: Span, least: f64) -> Span {
        let len = (self.len() / factor).max(least).min(all.len());
        let share = ((at - self.from) / self.len()).clamp(0.0, 1.0);
        let from = at - share * len;
        Span::new(from, from + len).inside(all)
    }

    pub fn shift(self, by: f64, all: Span) -> Span {
        Span::new(self.from + by, self.to + by).inside(all)
    }

    /// Turns the page when a mark that was in view leaves it.
    pub fn follow(self, before: f64, now: f64, all: Span) -> Span {
        if self.contains(before) && !self.contains(now) {
            self.shift(now - self.from - self.len() * 0.05, all)
        } else {
            self
        }
    }
}

/// Multiples of 1, 2 or 5 (times a power of ten, at least `least`) between the ends,
/// at most about `most` of them.
pub fn round_steps(s: Span, most: usize, least: f64) -> Vec<f64> {
    let room = (s.len() / most.max(1) as f64).max(least);
    let ten = 10f64.powf(room.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .map(|k| k * ten)
        .into_iter()
        .find(|v| *v >= room * 0.999)
        .unwrap_or(ten * 10.0);
    let first = (s.from / step).ceil() as i64;
    let last = (s.to / step).floor() as i64;
    (first..=last).map(|i| i as f64 * step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Span = Span {
        from: 0.0,
        to: 300.0,
    };

    #[test]
    fn zoom_keeps_the_place_under_the_mouse() {
        let a = ALL.zoom(2.0, 100.0, ALL, 0.2);
        assert_eq!(a, Span::new(50.0, 200.0));
        let b = a.zoom(3.0, 80.0, ALL, 0.2);
        assert!((b.len() - 50.0).abs() < 1e-9);
        assert!(((80.0 - b.from) / b.len() - 0.2).abs() < 1e-9);
        // and back out: never more than everything
        assert_eq!(b.zoom(0.01, 80.0, ALL, 0.2), ALL);
        // never less than the limit, also at the end
        let c = ALL.zoom(1e9, 300.0, ALL, 0.2);
        assert!((c.len() - 0.2).abs() < 1e-9 && c.to <= 300.0 + 1e-9);
        // a file shorter than the limit
        let tiny = Span::new(0.0, 0.1);
        assert_eq!(tiny.zoom(4.0, 0.05, tiny, 0.2), tiny);
    }

    #[test]
    fn moving_stops_at_the_ends() {
        let a = Span::new(50.0, 100.0);
        assert_eq!(a.shift(-80.0, ALL), Span::new(0.0, 50.0));
        assert_eq!(a.shift(1e6, ALL), Span::new(250.0, 300.0));
    }

    #[test]
    fn follows_only_what_was_in_view() {
        let a = Span::new(50.0, 100.0);
        assert_eq!(a.follow(99.0, 100.0, ALL), a);
        assert_eq!(a.follow(99.9, 100.1, ALL), Span::new(97.6, 147.6));
        // moved away by hand: stays
        assert_eq!(a.follow(200.0, 201.0, ALL), a);
        // a jump back
        assert_eq!(a.follow(60.0, 1.0, ALL), Span::new(0.0, 50.0));
    }

    #[test]
    fn labels_are_round() {
        assert_eq!(
            round_steps(Span::new(310.0, 890.0), 6, 1.0),
            [400.0, 500.0, 600.0, 700.0, 800.0]
        );
        assert_eq!(round_steps(Span::new(0.0, 3.0), 30, 1.0).len(), 4);
        assert!(round_steps(Span::new(20.0, 20_000.0), 8, 1.0).len() <= 8);
    }
}
