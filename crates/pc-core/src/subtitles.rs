//! Subtitle files next to a video or picked by hand: SubRip (`.srt`) and WebVTT (`.vtt`).

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    /// Seconds.
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Subtitle files whose name starts like the video's: `film.srt`, `film.en.srt`.
pub fn sidecars(video: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str()))
    else {
        return Vec::new();
    };
    let stem = stem.to_lowercase();
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            (name.ends_with(".srt") || name.ends_with(".vtt"))
                && name
                    .strip_prefix(&stem)
                    .is_some_and(|rest| rest.starts_with('.') && rest.matches('.').count() <= 2)
        })
        .collect();
    v.sort_by_key(|p| p.as_os_str().len());
    v
}

pub fn load(path: &Path) -> std::io::Result<Vec<Cue>> {
    Ok(parse(&decode(&std::fs::read(path)?)))
}

/// UTF-8 or UTF-16 with a mark at the start, otherwise UTF-8, otherwise Windows-1252.
fn decode(b: &[u8]) -> String {
    let wide = |f: fn([u8; 2]) -> u16| {
        let v: Vec<u16> = b[2..].as_chunks::<2>().0.iter().map(|c| f(*c)).collect();
        String::from_utf16_lossy(&v)
    };
    match b {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        _ => {
            String::from_utf8(b.to_vec()).unwrap_or_else(|_| b.iter().map(|c| cp1252(*c)).collect())
        }
    }
}

fn cp1252(c: u8) -> char {
    match c {
        0x80 => '€',
        0x84 => '„',
        0x85 => '…',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x96 => '–',
        0x97 => '—',
        _ => c as char,
    }
}

fn parse_time(s: &str) -> Option<f64> {
    let s = s.split_whitespace().next()?.replace(',', ".");
    let mut t = 0.0;
    let mut n = 0;
    for p in s.split(':') {
        t = t * 60.0 + p.parse::<f64>().ok().filter(|v| *v >= 0.0)?;
        n += 1;
    }
    (n == 2 || n == 3).then_some(t)
}

/// Removes `<i>`, `<font …>` and `{\an8}` marks.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(i) = rest.find(['<', '{']) {
        let close = if rest[i..].starts_with('<') { '>' } else { '}' };
        let inner = &rest[i + 1..];
        let is_tag = inner.starts_with(|c: char| {
            c.is_ascii_alphabetic() || c == '/' || c == '\\' || c.is_ascii_digit()
        });
        match inner.find(close) {
            Some(e) if is_tag => {
                out.push_str(&rest[..i]);
                rest = &inner[e + 1..];
            }
            _ => {
                out.push_str(&rest[..=i]);
                rest = inner;
            }
        }
    }
    out.push_str(rest);
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

pub fn parse(text: &str) -> Vec<Cue> {
    let mut out = Vec::new();
    let mut lines = text.lines().map(str::trim_end).peekable();
    while let Some(l) = lines.next() {
        let Some((a, b)) = l.split_once("-->") else {
            continue;
        };
        let (Some(start), Some(end)) = (parse_time(a), parse_time(b)) else {
            continue;
        };
        let mut body: Vec<String> = Vec::new();
        while let Some(t) = lines.next_if(|l| !l.trim().is_empty()) {
            body.push(plain(t.trim()));
        }
        let text = body.join("\n");
        if end > start && !text.trim().is_empty() {
            out.push(Cue { start, end, text });
        }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

/// The text shown at `t`, several cues below each other.
pub fn at(cues: &[Cue], t: f64) -> Option<String> {
    let v: Vec<&str> = cues
        .iter()
        .take_while(|c| c.start <= t)
        .filter(|c| t < c.end)
        .map(|c| c.text.as_str())
        .collect();
    (!v.is_empty()).then(|| v.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_and_vtt() {
        let c = parse("1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hello</i>\r\nthere\r\n\r\n2\r\n00:00:02,000 --> 00:00:03,000\r\n{\\an8}Top\r\n");
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].text, "Hello\nthere");
        assert_eq!(at(&c, 2.2).as_deref(), Some("Hello\nthere\nTop"));
        assert_eq!(at(&c, 0.5), None);
        assert_eq!(at(&c, 3.0), None);
        let v = parse("WEBVTT\n\nintro\n00:01.000 --> 00:02.000 align:start\na < b &amp; c\n");
        assert_eq!(v[0].start, 1.0);
        assert_eq!(v[0].text, "a < b & c");
    }

    #[test]
    fn encodings() {
        assert_eq!(decode(b"\xEF\xBB\xBFa"), "a");
        assert_eq!(decode(b"\xFF\xFEa\0"), "a");
        assert_eq!(decode(b"gr\xFC\xDFe"), "grüße");
    }

    #[test]
    fn broken_input() {
        assert!(parse("x --> y\n\n00:00:05,000 --> 00:00:01,000\nback\n").is_empty());
    }
}
