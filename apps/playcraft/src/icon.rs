//! Own program icon: a picture frame around a play triangle, drawn in code.

const DARK: [f32; 3] = [20.0, 50.0, 59.0];
const TEAL: [f32; 3] = [95.0, 211.0, 188.0];
const WHITE: [f32; 3] = [255.0, 255.0, 255.0];

/// Distance to the line from `a` to `b`.
fn segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

/// RGBA pixels of a square icon. The motif is laid out on 120 x 120 units.
pub fn rgba(size: u32) -> Vec<u8> {
    let k = 120.0 / size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = ((x as f32 + 0.5) * k, (y as f32 + 0.5) * k);
            // coverage of a shape whose edge is `d` units away
            let cover = |d: f32| (0.5 - d / k).clamp(0.0, 1.0);
            let q = ((p.0 - 60.0).abs() - 33.0, (p.1 - 60.0).abs() - 33.0);
            let plate =
                (q.0.max(0.0).powi(2) + q.1.max(0.0).powi(2)).sqrt() + q.0.max(q.1).min(0.0) - 27.0;
            // the four corners are mirror images of the top left one
            let m = (60.0 - (p.0 - 60.0).abs(), 60.0 - (p.1 - 60.0).abs());
            let width = if size <= 24 { 5.5 } else { 4.0 };
            let corner =
                segment(m, (26.0, 26.0), (26.0, 46.0)).min(segment(m, (26.0, 26.0), (46.0, 26.0)))
                    - width;
            let (a, b, c) = ((50.0, 42.0), (80.0, 60.0), (50.0, 78.0));
            let side = |a: (f32, f32), b: (f32, f32)| {
                (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) >= 0.0
            };
            let inside = side(a, b) && side(b, c) && side(c, a);
            let edge = segment(p, a, b).min(segment(p, b, c)).min(segment(p, c, a));
            let triangle = if inside { -edge } else { edge } - 2.5;
            let mut col = DARK;
            for (cov, over) in [(cover(corner), TEAL), (cover(triangle), WHITE)] {
                for i in 0..3 {
                    col[i] += (over[i] - col[i]) * cov;
                }
            }
            out.extend(col.map(|c| c.round() as u8));
            out.push((cover(plate) * 255.0).round() as u8);
        }
    }
    out
}

/// Writes the icon in several sizes as .ico (for installer and shortcuts).
pub fn write_ico(path: &std::path::Path) -> anyhow::Result<()> {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    let frames = [16u32, 20, 24, 32, 40, 48, 64, 128, 256]
        .iter()
        .map(|&s| IcoFrame::as_png(&rgba(s), s, s, image::ExtendedColorType::Rgba8))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    IcoEncoder::new(std::fs::File::create(path)?).encode_images(&frames)?;
    Ok(())
}
