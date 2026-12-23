//! Measures decoded pictures in their own code values, before any conversion.

/// One picture as the decoder delivers it: luma rows, then rows of Cb and Cr in
/// turns with half the size. 10 bit values lie in the upper bits of 16.
#[derive(Clone, Copy)]
pub struct Planes<'a> {
    pub luma: &'a [u8],
    pub chroma: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub ten_bit: bool,
}

impl Planes<'_> {
    fn get(plane: &[u8], ten_bit: bool, i: usize) -> u16 {
        if ten_bit {
            u16::from_le_bytes([plane[2 * i], plane[2 * i + 1]]) >> 6
        } else {
            u16::from(plane[i])
        }
    }

    /// Y, Cb and Cr of a pixel. Four pixels share their Cb and Cr.
    pub fn pixel(&self, x: usize, y: usize) -> [u16; 3] {
        let c = (y / 2 * self.width.div_ceil(2) + x / 2) * 2;
        [
            Self::get(self.luma, self.ten_bit, y * self.width + x),
            Self::get(self.chroma, self.ten_bit, c),
            Self::get(self.chroma, self.ten_bit, c + 1),
        ]
    }

    pub fn codes(&self) -> usize {
        if self.ten_bit {
            1024
        } else {
            256
        }
    }
}

/// Everything in code values of the file (0 to 255, or 1023 for 10 bit).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    /// Pixels per luma code value.
    pub histogram: Vec<u32>,
    pub min: u16,
    pub max: u16,
    pub mean: f64,
    /// Standard deviation of the luma: contrast.
    pub deviation: f64,
    /// Share of pixels at or below black, and at or above white.
    pub black: f64,
    pub white: f64,
    /// Variance of the Laplacian: high for fine detail, low for a soft picture.
    pub sharpness: f64,
    /// Mean absolute difference of the luma to the picture before.
    pub change: Option<f64>,
    pub mean_cb: f64,
    pub mean_cr: f64,
}

impl Stats {
    pub fn median(&self) -> u16 {
        let all: u64 = self.histogram.iter().map(|n| u64::from(*n)).sum();
        let mut sum = 0;
        for (i, n) in self.histogram.iter().enumerate() {
            sum += u64::from(*n);
            if sum * 2 >= all {
                return i as u16;
            }
        }
        0
    }

    /// Shannon entropy of the histogram in bits per pixel.
    pub fn entropy(&self) -> f64 {
        let all: f64 = self.histogram.iter().map(|n| f64::from(*n)).sum();
        -self
            .histogram
            .iter()
            .filter(|n| **n > 0)
            .map(|n| f64::from(*n) / all)
            .map(|p| p * p.log2())
            .sum::<f64>()
    }
}

/// `limits` are the code values of black and white, `before` is the luma plane of
/// the picture before.
pub fn measure(p: &Planes, before: Option<&[u8]>, limits: (u16, u16)) -> Stats {
    if p.ten_bit {
        run::<2>(p, before, limits)
    } else {
        run::<1>(p, before, limits)
    }
}

#[inline(always)]
fn code<const B: usize>(v: &[u8; B]) -> i32 {
    if B == 2 {
        i32::from(u16::from_le_bytes([v[0], v[1]]) >> 6)
    } else {
        i32::from(v[0])
    }
}

/// Sums over some rows.
struct Part {
    histogram: Vec<u32>,
    /// Of the Laplacian and its square.
    sum: i64,
    squares: i64,
    /// Of the differences to the picture before.
    moved: u64,
}

fn part<const B: usize>(
    luma: &[[u8; B]],
    before: Option<&[[u8; B]]>,
    (w, h): (usize, usize),
    rows: std::ops::Range<usize>,
    codes: usize,
) -> Part {
    let row = |y: usize| y * w..(y + 1) * w;
    // four counters, so equal neighbours do not wait for each other
    let mut counts = vec![[0u32; 4]; codes];
    let (mut sum, mut squares, mut moved) = (0i64, 0i64, 0u64);
    for y in rows {
        let here = &luma[row(y)];
        for four in here.chunks(4) {
            for (i, v) in four.iter().enumerate() {
                counts[code(v) as usize][i] += 1;
            }
        }
        if let Some(b) = before {
            let d = here.iter().zip(&b[row(y)]);
            moved += u64::from(d.map(|(a, b)| code(a).abs_diff(code(b))).sum::<u32>());
        }
        if w > 2 && y > 0 && y + 1 < h {
            let (up, down) = (&luma[row(y - 1)], &luma[row(y + 1)]);
            let mut line = [0i32; LINE];
            for from in (1..w - 1).step_by(LINE) {
                let n = LINE.min(w - 1 - from);
                let (l, r) = (&here[from - 1..][..n], &here[from + 1..][..n]);
                let (u, d, m) = (&up[from..][..n], &down[from..][..n], &here[from..][..n]);
                for i in 0..n {
                    line[i] =
                        4 * code(&m[i]) - code(&l[i]) - code(&r[i]) - code(&u[i]) - code(&d[i]);
                }
                // at most 64 x 4092^2: fits into 32 bit
                sum += i64::from(line[..n].iter().sum::<i32>());
                squares += i64::from(line[..n].iter().map(|v| v * v).sum::<i32>());
            }
        }
    }
    Part {
        histogram: counts.iter().map(|c| c.iter().sum()).collect(),
        sum,
        squares,
        moved,
    }
}

/// Pixels whose squares are added up in 32 bit.
const LINE: usize = 64;

fn run<const B: usize>(p: &Planes, before: Option<&[u8]>, limits: (u16, u16)) -> Stats {
    let (w, h) = (p.width, p.height);
    let luma = p.luma.as_chunks::<B>().0;
    // bands of rows on several processor cores
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get() / 2);
    let band = h.div_ceil(cores.clamp(1, 4)).max(1);
    let before = before.filter(|b| b.len() == p.luma.len());
    let before = before.map(|b| b.as_chunks::<B>().0);
    let parts: Vec<Part> = std::thread::scope(|s| {
        let work: Vec<_> = (0..h)
            .step_by(band)
            .map(|y| s.spawn(move || part(luma, before, (w, h), y..(y + band).min(h), p.codes())))
            .collect();
        work.into_iter().filter_map(|t| t.join().ok()).collect()
    });
    let mut histogram = vec![0u32; p.codes()];
    let (mut sum, mut squares, mut moved) = (0i64, 0i64, 0u64);
    for q in &parts {
        for (a, b) in histogram.iter_mut().zip(&q.histogram) {
            *a += b;
        }
        sum += q.sum;
        squares += q.squares;
        moved += q.moved;
    }
    let all = luma.len().max(1) as f64;
    let moment = |f: &dyn Fn(f64) -> f64| {
        let codes = histogram.iter().enumerate();
        codes.map(|(i, n)| f(i as f64) * f64::from(*n)).sum::<f64>() / all
    };
    let mean = moment(&|v| v);
    let deviation = moment(&|v| (v - mean).powi(2)).sqrt();
    let share = |r: &[u32]| r.iter().map(|n| f64::from(*n)).sum::<f64>() / all;
    let inner = (w.saturating_sub(2) * h.saturating_sub(2)).max(1) as f64;
    let change = before.map(|_| moved as f64 / all);
    let (mut cb, mut cr) = (0u64, 0u64);
    let chroma = p.chroma.as_chunks::<B>().0;
    for c in chroma.as_chunks::<2>().0 {
        cb += code(&c[0]) as u64;
        cr += code(&c[1]) as u64;
    }
    let pairs = (chroma.len() / 2).max(1) as f64;
    Stats {
        min: histogram.iter().position(|n| *n > 0).unwrap_or(0) as u16,
        max: histogram.iter().rposition(|n| *n > 0).unwrap_or(0) as u16,
        mean,
        deviation,
        black: share(&histogram[..=usize::from(limits.0)]),
        white: share(&histogram[usize::from(limits.1)..]),
        sharpness: squares as f64 / inner - (sum as f64 / inner).powi(2),
        change,
        mean_cb: cb as f64 / pairs,
        mean_cr: cr as f64 / pairs,
        histogram,
    }
}

/// Counts for a graph: `width` x `height`, the first row is the highest value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u32>,
}

impl Counts {
    /// Every point three wide and high, so that a single colour does not vanish.
    pub fn thicker(&self) -> Counts {
        let mut data = vec![0; self.data.len()];
        for (i, n) in self.data.iter().enumerate().filter(|(_, n)| **n > 0) {
            let (x, y) = (i % self.width, i / self.width);
            for y in y.saturating_sub(1)..(y + 2).min(self.height) {
                let row = &mut data[y * self.width..][..self.width];
                for v in &mut row[x.saturating_sub(1)..(x + 2).min(self.width)] {
                    *v = (*v).max(*n);
                }
            }
        }
        Counts { data, ..*self }
    }

    pub fn graph(&self) -> Graph {
        let top = self.data.iter().copied().max().unwrap_or(0).max(1) as f32;
        let scale = 254.0 / (1.0 + top).ln();
        Graph {
            width: self.width,
            height: self.height,
            levels: self
                .data
                .iter()
                .map(|n| match n {
                    0 => 0,
                    n => 1 + ((1.0 + *n as f32).ln() * scale) as u8,
                })
                .collect(),
        }
    }
}

/// [`Counts`] ready to be painted: 0 for none, then up to 255 by the logarithm, so
/// few pixels stay visible beside many.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    pub width: usize,
    pub height: usize,
    pub levels: Vec<u8>,
}

/// Waveform: which luma values (up) each part of the picture has from left to right.
pub fn waveform(p: &Planes, width: usize) -> Counts {
    let width = width.min(p.width).max(1);
    let shift = if p.ten_bit { 2 } else { 0 };
    let mut data = vec![0u32; width * 256];
    let to: Vec<usize> = (0..p.width).map(|x| x * width / p.width).collect();
    for y in 0..p.height {
        for (x, to) in to.iter().enumerate() {
            let v = Planes::get(p.luma, p.ten_bit, y * p.width + x) >> shift;
            data[(255 - usize::from(v)) * width + to] += 1;
        }
    }
    Counts {
        width,
        height: 256,
        data,
    }
}

/// Vectorscope: Cb to the right, Cr upwards, no colour in the middle.
pub fn vectors(p: &Planes) -> Counts {
    let shift = if p.ten_bit { 2 } else { 0 };
    let mut data = vec![0u32; 256 * 256];
    let pairs = p.width.div_ceil(2) * p.height.div_ceil(2);
    for i in 0..pairs {
        let cb = Planes::get(p.chroma, p.ten_bit, 2 * i) >> shift;
        let cr = Planes::get(p.chroma, p.ten_bit, 2 * i + 1) >> shift;
        data[(255 - usize::from(cr)) * 256 + usize::from(cb)] += 1;
    }
    Counts {
        width: 256,
        height: 256,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 8 x 4 picture: left half 16, right half 235, one pixel 100.
    fn picture() -> (Vec<u8>, Vec<u8>) {
        let mut l: Vec<u8> = (0..32).map(|i| if i % 8 < 4 { 16 } else { 235 }).collect();
        l[9] = 100;
        let c = (0..8).flat_map(|i| [100 + i, 200]).collect();
        (l, c)
    }

    fn wide(v: &[u8]) -> Vec<u8> {
        // the same values times four as 10 bit
        v.iter()
            .flat_map(|v| ((u16::from(*v) * 4) << 6).to_le_bytes())
            .collect()
    }

    #[test]
    fn numbers_of_a_known_picture() {
        let (l, c) = picture();
        let p = Planes {
            luma: &l,
            chroma: &c,
            width: 8,
            height: 4,
            ten_bit: false,
        };
        let mut before = l.clone();
        before[0] += 64;
        let s = measure(&p, Some(&before), (16, 235));
        let mean = (15.0 * 16.0 + 100.0 + 16.0 * 235.0) / 32.0;
        assert_eq!((s.min, s.max, s.median()), (16, 235, 100));
        assert!((s.mean - mean).abs() < 1e-9);
        let var =
            (15.0 * (16.0 - mean).powi(2) + (100.0 - mean).powi(2) + 16.0 * (235.0 - mean).powi(2))
                / 32.0;
        assert!((s.deviation - var.sqrt()).abs() < 1e-9);
        assert_eq!((s.black, s.white), (15.0 / 32.0, 0.5));
        assert_eq!(s.change, Some(2.0));
        assert_eq!((s.mean_cb, s.mean_cr), (103.5, 200.0));
        let entropy = -(15.0f64 / 32.0 * (15.0f64 / 32.0).log2() - 5.0 / 32.0 - 0.5);
        assert!((s.entropy() - entropy).abs() < 1e-9);
        // Laplacian by hand: row 1 and row 2 of the inside
        let lap = [
            336.0, -84.0, -219.0, 219.0, 0.0, 0.0, -84.0, 0.0, -219.0, 219.0, 0.0, 0.0,
        ];
        let m = lap.iter().sum::<f64>() / 12.0;
        let v = lap.iter().map(|x| x * x).sum::<f64>() / 12.0 - m * m;
        assert!((s.sharpness - v).abs() < 1e-6, "{} {v}", s.sharpness);
        assert_eq!(p.pixel(1, 1), [100, 100, 200]);
        assert_eq!(p.pixel(7, 3), [235, 107, 200]);

        // 10 bit gives four times the values
        let (l2, c2) = (wide(&l), wide(&c));
        let q = Planes {
            luma: &l2,
            chroma: &c2,
            ten_bit: true,
            ..p
        };
        let t = measure(&q, Some(&wide(&before)), (64, 940));
        assert_eq!(
            (t.min, t.max, t.black, t.white),
            (64, 940, s.black, s.white)
        );
        assert!((t.mean - 4.0 * s.mean).abs() < 1e-9 && t.change == Some(8.0));
        assert!((t.sharpness - 16.0 * s.sharpness).abs() < 1e-6);
        assert_eq!(q.pixel(1, 1), [400, 400, 800]);
        assert_eq!(waveform(&p, 4), waveform(&q, 4));
        assert_eq!(vectors(&p), vectors(&q));
    }

    #[test]
    fn graphs_count_every_pixel() {
        let (l, c) = picture();
        let p = Planes {
            luma: &l,
            chroma: &c,
            width: 8,
            height: 4,
            ten_bit: false,
        };
        let w = waveform(&p, 4);
        assert_eq!(w.data.iter().sum::<u32>(), 32);
        assert_eq!(w.data[(255 - 100) * 4], 1);
        assert_eq!(w.data[(255 - 235) * 4 + 3], 8);
        let v = vectors(&p);
        assert_eq!(v.data.iter().sum::<u32>(), 8);
        assert_eq!(v.data[(255 - 200) * 256 + 107], 1);
        let g = w.graph();
        assert_eq!((g.levels[0], g.levels.iter().max()), (0, Some(&255)));
        // eight points in a row become ten by three
        assert_eq!(v.thicker().data.iter().filter(|n| **n > 0).count(), 30);
        // another size before: no comparison
        assert_eq!(measure(&p, Some(&l[1..]), (16, 235)).change, None);
    }
}
