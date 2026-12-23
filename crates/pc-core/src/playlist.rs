//! The play queue: files of a folder or a selection, their order, repeat and shuffle.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "asf", "mpg", "mpeg", "m2v", "ts", "m2ts",
    "mts", "3gp", "3g2", "3gpp",
];

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "m4a", "aac", "flac", "wav", "wma", "ogg", "oga", "opus",
];

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn is_video(path: &Path) -> bool {
    has_extension(path, VIDEO_EXTENSIONS)
}

pub fn is_audio(path: &Path) -> bool {
    has_extension(path, AUDIO_EXTENSIONS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Music,
    Video,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Kind> {
        if is_audio(path) {
            Some(Kind::Music)
        } else {
            is_video(path).then_some(Kind::Video)
        }
    }
}

pub fn is_media(path: &Path) -> bool {
    is_video(path) || is_audio(path)
}

/// Compares names the way people count: `clip 2` comes before `clip 10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (la, lb) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (la.as_str(), lb.as_str());
    loop {
        match (x.chars().next(), y.chars().next()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
                let (n, m) = (digits(x), digits(y));
                let (p, q) = (
                    x[..n].trim_start_matches('0'),
                    y[..m].trim_start_matches('0'),
                );
                let o = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
                if o != Ordering::Equal {
                    return o;
                }
                (x, y) = (&x[n..], &y[m..]);
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                (x, y) = (&x[c.len_utf8()..], &y[d.len_utf8()..]);
            }
        }
    }
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Most files taken from one folder.
const MAX_FILES: usize = 20_000;

/// The videos and songs directly inside `dir`, sorted by name, then the songs of
/// its subfolders: music usually lies in a folder per artist and album.
pub fn media_in(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    collect(dir, 0, &mut out)?;
    Ok(out)
}

fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    for e in std::fs::read_dir(dir)?.flatten() {
        // links are not followed, so there are no circles
        let Ok(t) = e.file_type() else { continue };
        let p = e.path();
        if t.is_dir() {
            dirs.push(p);
        } else if is_audio(&p) || depth == 0 && is_video(&p) {
            files.push(p);
        }
    }
    let by_name = |a: &PathBuf, b: &PathBuf| natural_cmp(&file_name(a), &file_name(b));
    files.sort_by(by_name);
    dirs.sort_by(by_name);
    out.append(&mut files);
    out.truncate(MAX_FILES);
    for d in dirs {
        if depth < 6 && out.len() < MAX_FILES {
            // a folder that may not be read does not spoil the others
            let _ = collect(&d, depth + 1, out);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn cycle(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

#[derive(Default, Debug)]
pub struct Playlist {
    items: Vec<PathBuf>,
    /// Play order: positions in `items`.
    order: Vec<usize>,
    /// Current place in `order`.
    at: usize,
    pub repeat: Repeat,
    shuffle: bool,
    seed: u64,
}

impl Playlist {
    pub fn items(&self) -> &[PathBuf] {
        &self.items
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn current_index(&self) -> Option<usize> {
        self.order.get(self.at).copied()
    }
    pub fn current(&self) -> Option<&PathBuf> {
        self.items.get(self.current_index()?)
    }
    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn set(&mut self, items: Vec<PathBuf>, start: usize) {
        self.items = items;
        self.reorder(start);
    }

    /// Adds files at the end; files already in the list are skipped.
    pub fn add(&mut self, files: Vec<PathBuf>) {
        let cur = self.current_index().unwrap_or(0);
        let mut there: HashSet<PathBuf> = self.items.iter().cloned().collect();
        for f in files {
            if there.insert(f.clone()) {
                self.items.push(f);
            }
        }
        self.reorder(cur);
    }

    /// Removes a file. The current file becomes the one that took its place.
    pub fn remove(&mut self, index: usize) {
        if index >= self.items.len() {
            return;
        }
        let cur = self.current_index().unwrap_or(0);
        self.items.remove(index);
        let cur = if index < cur { cur - 1 } else { cur };
        self.reorder(cur.min(self.items.len().saturating_sub(1)));
    }

    /// Moves a file to another place; the current file stays current.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return;
        }
        let cur = self.current().cloned();
        let it = self.items.remove(from);
        self.items.insert(to, it);
        let at = cur.and_then(|c| self.items.iter().position(|p| *p == c));
        self.reorder(at.unwrap_or(0));
    }

    pub fn set_shuffle(&mut self, on: bool, seed: u64) {
        self.shuffle = on;
        self.seed = seed;
        self.reorder(self.current_index().unwrap_or(0));
    }

    pub fn select(&mut self, index: usize) {
        if let Some(p) = self.order.iter().position(|i| *i == index) {
            self.at = p;
        }
    }

    fn reorder(&mut self, current: usize) {
        self.order = (0..self.items.len()).collect();
        self.at = current.min(self.items.len().saturating_sub(1));
        if self.shuffle && self.items.len() > 1 {
            self.order.swap(0, self.at);
            self.at = 0;
            let mut x = self.seed | 1;
            for i in (2..self.order.len()).rev() {
                // xorshift: good enough to mix a list
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                self.order.swap(i, 1 + (x % i as u64) as usize);
            }
        }
    }

    fn neighbour(&self, step: isize) -> Option<usize> {
        let n = self.order.len() as isize;
        if n == 0 {
            return None;
        }
        let p = self.at as isize + step;
        if (0..n).contains(&p) {
            Some(p as usize)
        } else if self.repeat == Repeat::All {
            Some(p.rem_euclid(n) as usize)
        } else {
            None
        }
    }

    pub fn has(&self, step: isize) -> bool {
        self.neighbour(step).is_some()
    }

    /// The file that a step would lead to.
    pub fn peek(&self, step: isize) -> Option<&PathBuf> {
        self.neighbour(step).map(|p| &self.items[self.order[p]])
    }

    /// Goes to the next (1) or previous (-1) file; false at the end of the list.
    pub fn go(&mut self, step: isize) -> bool {
        match self.neighbour(step) {
            Some(p) => {
                self.at = p;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(n: usize) -> Playlist {
        let mut p = Playlist::default();
        p.set(
            (0..n).map(|i| PathBuf::from(format!("{i}.mp4"))).collect(),
            0,
        );
        p
    }

    #[test]
    fn folders_with_music_below() {
        let root = std::env::temp_dir().join(format!("playcraft-media-{}", std::process::id()));
        for f in [
            "b.mp4",
            "a.MP3",
            "notes.txt",
            "Artist/Album 10/1.flac",
            "Artist/Album 2/2.ogg",
            "Artist/Album 2/clip.mp4",
        ] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        let names: Vec<String> = media_in(&root)
            .unwrap()
            .iter()
            .map(|p| file_name(p))
            .collect();
        // videos only from the folder itself, music from below too, album 2 before 10
        assert_eq!(names, ["a.MP3", "b.mp4", "2.ogg", "1.flac"]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(media_in(&root).is_err());
    }

    #[test]
    fn natural_order() {
        let mut v = vec![
            "clip 10.mp4",
            "Clip 2.mp4",
            "clip 1.mp4",
            "b.mp4",
            "clip 02b.mp4",
            "ä.mp4",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            [
                "b.mp4",
                "clip 1.mp4",
                "Clip 2.mp4",
                "clip 02b.mp4",
                "clip 10.mp4",
                "ä.mp4"
            ]
        );
    }

    #[test]
    fn only_videos() {
        assert!(is_video(Path::new("a/B.MP4")));
        assert!(!is_video(Path::new("a/b.srt")));
        assert!(!is_video(Path::new("mp4")));
    }

    #[test]
    fn steps_and_repeat() {
        let mut p = list(3);
        assert!(!p.go(-1));
        assert!(p.go(1) && p.go(1) && !p.go(1));
        p.repeat = Repeat::All;
        assert!(p.go(1));
        assert_eq!(p.current_index(), Some(0));
        assert!(p.go(-1));
        assert_eq!(p.current_index(), Some(2));
    }

    #[test]
    fn shuffle_plays_every_file_once() {
        let mut p = list(20);
        p.select(7);
        p.set_shuffle(true, 12345);
        assert_eq!(p.current_index(), Some(7));
        let mut seen = vec![7];
        while p.go(1) {
            seen.push(p.current_index().unwrap());
        }
        assert_ne!(seen, (0..20).collect::<Vec<_>>());
        seen.sort();
        assert_eq!(seen, (0..20).collect::<Vec<_>>());
        p.select(4);
        p.set_shuffle(false, 0);
        assert_eq!(p.current_index(), Some(4));
        assert_eq!(p.peek(1).unwrap(), Path::new("5.mp4"));
    }

    #[test]
    fn edit_keeps_current() {
        let mut p = list(5);
        p.select(3);
        p.remove(0);
        assert_eq!(p.current().unwrap(), Path::new("3.mp4"));
        p.move_item(2, 0);
        assert_eq!(p.current().unwrap(), Path::new("3.mp4"));
        assert_eq!(p.current_index(), Some(0));
        p.add(vec!["1.mp4".into(), "new.mp4".into()]);
        assert_eq!(p.items().len(), 5);
        assert_eq!(p.current().unwrap(), Path::new("3.mp4"));
        for _ in 0..5 {
            p.remove(0);
        }
        assert!(p.current().is_none() && !p.go(1));
    }
}
