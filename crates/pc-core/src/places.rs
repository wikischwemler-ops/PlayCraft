//! Where the user stopped watching a video, kept for days in a small file.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// More videos than this are not kept, the oldest go first.
const MAX: usize = 1000;
/// Shorter videos always start at the beginning.
const SHORTEST: f64 = 60.0;
/// So close to the start nothing is worth going on with.
const START: f64 = 10.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Place {
    video: PathBuf,
    /// Another file under the same name starts at the beginning.
    bytes: u64,
    seconds: f64,
}

/// The list, newest first. Every change reads the file again, so several windows
/// do not undo each other.
#[derive(Clone, Debug)]
pub struct Places {
    file: PathBuf,
}

impl Places {
    /// Beside the settings.
    pub fn beside(config: &Path) -> Places {
        Places {
            file: config.with_extension("places.json"),
        }
    }

    fn load(&self) -> Vec<Place> {
        std::fs::read(&self.file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Where to go on with this video.
    pub fn get(&self, video: &Path) -> Option<f64> {
        let bytes = std::fs::metadata(video).ok()?.len();
        let all = self.load();
        let p = all.iter().find(|p| p.video == video && p.bytes == bytes)?;
        (p.seconds.is_finite() && p.seconds > 0.0).then_some(p.seconds)
    }

    /// Keeps the place, or forgets the video if it was hardly begun or is over.
    pub fn put(&self, video: &Path, seconds: f64, length: f64) -> anyhow::Result<()> {
        let old = self.load();
        let mut all = old.clone();
        all.retain(|p| p.video != video);
        if worth_keeping(seconds, length) {
            let bytes = std::fs::metadata(video)?.len();
            let video = video.to_path_buf();
            all.insert(
                0,
                Place {
                    video,
                    bytes,
                    seconds,
                },
            );
            all.truncate(MAX);
        }
        if all == old {
            return Ok(());
        }
        if let Some(d) = self.file.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = self
            .file
            .with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec(&all)?)?;
        std::fs::rename(&tmp, &self.file)?;
        Ok(())
    }

    pub fn forget_all(&self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

/// The last 3 percent, at least 10 seconds and at most 3 minutes, are the credits.
fn worth_keeping(seconds: f64, length: f64) -> bool {
    let credits = (length * 0.03).clamp(10.0, 180.0);
    length >= SHORTEST && seconds >= START && seconds < length - credits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_worth_keeping() {
        assert!(worth_keeping(1800.0, 5400.0));
        assert!(!worth_keeping(4.0, 5400.0));
        assert!(!worth_keeping(5300.0, 5400.0));
        assert!(worth_keeping(5200.0, 5400.0));
        assert!(!worth_keeping(20.0, 40.0));
        assert!(!worth_keeping(20.0, 0.0));
    }

    #[test]
    fn a_place_stays_until_the_video_is_over() {
        let dir = std::env::temp_dir().join(format!("playcraft-places-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.mp4"), dir.join("b.mp4"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "two").unwrap();
        let first = Places::beside(&dir.join("config.json"));
        let second = first.clone();
        assert_eq!(first.get(&a), None);
        first.put(&a, 1800.0, 5400.0).unwrap();
        second.put(&b, 60.0, 600.0).unwrap();
        assert_eq!((first.get(&a), first.get(&b)), (Some(1800.0), Some(60.0)));
        first.put(&a, 1900.0, 5400.0).unwrap();
        assert_eq!(second.get(&a), Some(1900.0));
        // watched to the end
        first.put(&a, 5399.0, 5400.0).unwrap();
        assert_eq!((first.get(&a), first.get(&b)), (None, Some(60.0)));
        // another file under the same name
        std::fs::write(&b, "longer").unwrap();
        assert_eq!(first.get(&b), None);
        std::fs::write(&first.file, "nonsense").unwrap();
        assert_eq!(first.get(&b), None);
        first.forget_all();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
