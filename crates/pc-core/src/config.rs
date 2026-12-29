//! Settings and recent files, stored as JSON in the user's profile.

use crate::colours::Colours;
use crate::playlist::{Kind, Repeat};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    #[default]
    Lines,
    Mountains,
    Terrain,
    Dots,
    Head,
    Circle,
    Stage,
    Bars,
    Waterfall,
    Helix,
    Field,
    Phase,
    Analytic,
    Trace,
    Hologram,
    Rings,
    Plasma,
    Stream,
    Tunnel,
    Harmony,
}

impl Look {
    pub const ALL: [Look; 20] = [
        Look::Lines,
        Look::Mountains,
        Look::Terrain,
        Look::Dots,
        Look::Head,
        Look::Circle,
        Look::Stage,
        Look::Bars,
        Look::Waterfall,
        Look::Helix,
        Look::Field,
        Look::Phase,
        Look::Analytic,
        Look::Trace,
        Look::Hologram,
        Look::Rings,
        Look::Plasma,
        Look::Stream,
        Look::Tunnel,
        Look::Harmony,
    ];

    /// Shows measured values with axes and units.
    pub fn is_measure(self) -> bool {
        (Look::Waterfall as usize..=Look::Trace as usize).contains(&(self as usize))
    }

    /// One of the futuristic looks.
    pub fn is_future(self) -> bool {
        self as usize >= Look::Hologram as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Look::Lines => "Light lines",
            Look::Mountains => "Mountains",
            Look::Terrain => "3D mountains",
            Look::Dots => "LED dots",
            Look::Head => "Net around the head",
            Look::Circle => "Circle of directions",
            Look::Stage => "Sound stage",
            Look::Bars => "Bars",
            Look::Waterfall => "Waterfall spectrum",
            Look::Helix => "Pitch helix",
            Look::Field => "Stereo field",
            Look::Phase => "Phase space",
            Look::Analytic => "Analytic signal",
            Look::Trace => "Stereo trace",
            Look::Hologram => "Hologram",
            Look::Rings => "Cockpit rings",
            Look::Plasma => "Plasma field",
            Look::Stream => "Particle stream",
            Look::Tunnel => "Sound tunnel",
            Look::Harmony => "Harmony net",
        }
    }
}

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
    /// Videos go on where the user stopped watching.
    pub go_on: bool,
    /// The moving picture under a song.
    pub look: Look,
    /// A large cover with the moving picture below it, instead of a small one in
    /// the corner and the moving picture in the whole place.
    pub large_cover: bool,
    /// Of the spectrogram.
    pub colours: Colours,
    /// "light", "dark" or "system" (like Windows).
    pub mode: String,
    /// Id of the colour theme.
    pub theme: String,
    pub recent_files: Vec<PathBuf>,
    /// Folders the user played or added, newest first; they stay until removed by
    /// hand. A folder with both kinds can be in both lists.
    pub music_folders: Vec<PathBuf>,
    pub video_folders: Vec<PathBuf>,
    /// The single list of earlier versions, sorted into the two above at start.
    #[serde(skip_serializing_if = "Vec::is_empty")]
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
            go_on: true,
            look: Look::default(),
            large_cover: false,
            colours: Colours::default(),
            mode: "light".into(),
            theme: "petrol".into(),
            recent_files: Vec::new(),
            music_folders: Vec::new(),
            video_folders: Vec::new(),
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

/// Adds a folder on top. One that is there keeps its place, and none is dropped.
pub fn keep_folder(list: &mut Vec<PathBuf>, p: &Path) {
    if !list.iter().any(|x| x == p) {
        list.insert(0, p.to_path_buf());
    }
}

impl Config {
    pub fn folders(&self, kind: Kind) -> &Vec<PathBuf> {
        match kind {
            Kind::Music => &self.music_folders,
            Kind::Video => &self.video_folders,
        }
    }

    pub fn folders_mut(&mut self, kind: Kind) -> &mut Vec<PathBuf> {
        match kind {
            Kind::Music => &mut self.music_folders,
            Kind::Video => &mut self.video_folders,
        }
    }

    /// Takes over the folders another window has saved since `base` was read,
    /// without undoing what was added or removed here.
    pub fn merge_folders(&mut self, base: &Config, path: &Path) {
        let there = Config::load(path);
        for kind in [Kind::Music, Kind::Video] {
            let mut all = there.folders(kind).clone();
            let old = base.folders(kind);
            let new = self.folders_mut(kind);
            all.retain(|p| new.contains(p) || !old.contains(p));
            for p in new.iter().rev().filter(|p| !old.contains(p)) {
                keep_folder(&mut all, p);
            }
            *new = all;
        }
    }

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
    fn every_look_has_its_place_and_name() {
        for (i, look) in Look::ALL.into_iter().enumerate() {
            assert_eq!(look as usize, i);
            let same = Look::ALL.iter().filter(|l| l.name() == look.name());
            assert_eq!(same.count(), 1);
        }
    }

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

    #[test]
    fn folders_stay_and_windows_do_not_undo_each_other() {
        let p = std::env::temp_dir().join(format!("playcraft-dirs-{}.json", std::process::id()));
        let mut start = Config::default();
        for i in 0..40 {
            keep_folder(&mut start.music_folders, Path::new(&format!("{i}")));
        }
        keep_folder(&mut start.music_folders, Path::new("3"));
        assert_eq!(start.music_folders.len(), 40);
        assert_eq!(start.music_folders[0], Path::new("39"));
        start.save(&p).unwrap();
        // two windows with the same start: one adds, the other removes and adds
        let (mut a, mut b) = (start.clone(), start.clone());
        keep_folder(&mut a.music_folders, Path::new("a"));
        a.merge_folders(&start, &p);
        a.save(&p).unwrap();
        b.music_folders.retain(|x| x != Path::new("5"));
        keep_folder(&mut b.music_folders, Path::new("b"));
        b.merge_folders(&start, &p);
        assert_eq!(b.music_folders.len(), 41);
        assert_eq!(
            b.music_folders[..2],
            [PathBuf::from("b"), PathBuf::from("a")]
        );
        assert!(!b.music_folders.contains(&PathBuf::from("5")));
        assert!(b.video_folders.is_empty());
        std::fs::remove_file(&p).unwrap();
    }
}
