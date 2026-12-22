//! Settings and recent files, stored as JSON in the user's profile.

use crate::playlist::Repeat;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub volume: f32,
    pub muted: bool,
    pub repeat: Repeat,
    pub shuffle: bool,
    pub equalizer_on: bool,
    pub equalizer: [f32; 10],
    pub subtitle_size: f32,
    pub hardware: bool,
    /// Wheel away from you goes forward.
    pub wheel_reversed: bool,
    pub check_updates: bool,
    pub recent_files: Vec<PathBuf>,
    pub recent_folders: Vec<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            volume: 0.8,
            muted: false,
            repeat: Repeat::Off,
            shuffle: false,
            equalizer_on: false,
            equalizer: [0.0; 10],
            subtitle_size: 1.0,
            hardware: true,
            wheel_reversed: false,
            check_updates: true,
            recent_files: Vec::new(),
            recent_folders: Vec::new(),
        }
    }
}

/// Puts `p` in front of the list.
pub fn remember(list: &mut Vec<PathBuf>, p: &Path) {
    list.retain(|x| x != p);
    list.insert(0, p.to_path_buf());
    list.truncate(MAX_RECENT);
}

impl Config {
    /// `PLAYCRAFT_CONFIG` names another file, for tests and demos.
    pub fn default_path() -> PathBuf {
        std::env::var_os("PLAYCRAFT_CONFIG").map_or_else(
            || {
                PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
                    .join("PlayCraft")
                    .join("config.json")
            },
            PathBuf::from,
        )
    }

    /// Missing or damaged files give the default settings.
    pub fn load(path: &Path) -> Config {
        let mut c: Config = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        c.volume = c.volume.clamp(0.0, 1.0);
        c.subtitle_size = c.subtitle_size.clamp(0.5, 2.5);
        c
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_damage() {
        let p = std::env::temp_dir().join(format!("playcraft-test-{}.json", std::process::id()));
        let mut c = Config {
            volume: 0.3,
            repeat: Repeat::One,
            ..Default::default()
        };
        for i in 0..20 {
            remember(&mut c.recent_files, Path::new(&format!("{i}")));
        }
        remember(&mut c.recent_files, Path::new("15"));
        assert_eq!(c.recent_files.len(), MAX_RECENT);
        assert_eq!(
            c.recent_files[..2],
            [PathBuf::from("15"), PathBuf::from("19")]
        );
        c.save(&p).unwrap();
        assert_eq!(Config::load(&p), c);
        std::fs::write(&p, "{\"volume\": 7}").unwrap();
        assert_eq!(Config::load(&p).volume, 1.0);
        std::fs::write(&p, "nonsense").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        std::fs::remove_file(&p).unwrap();
    }
}
