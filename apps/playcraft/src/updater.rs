//! Looks for a newer release on GitHub, downloads its installer, checks it
//! against SHA256SUMS.txt and starts it.

use anyhow::Context;
use eframe::egui;
use pc_core::update::{self, Release};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading(String),
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    state: Arc<Mutex<State>>,
    quit: Arc<AtomicBool>,
}

/// `PLAYCRAFT_UPDATE_AS_VERSION` pretends another version, to test the way of
/// an update without a new release.
fn current_version() -> String {
    std::env::var("PLAYCRAFT_UPDATE_AS_VERSION").unwrap_or_else(|_| VERSION.into())
}

impl Updater {
    pub fn state(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// True once: the installer runs, so the player has to close.
    pub fn take_quit(&self) -> bool {
        self.quit.swap(false, Ordering::SeqCst)
    }

    fn run(&self, ctx: &egui::Context, first: State, job: impl FnOnce() -> State + Send + 'static) {
        if matches!(self.state(), State::Checking | State::Downloading(_)) {
            return;
        }
        let (state, ctx) = (self.state.clone(), ctx.clone());
        let set = move |s: State| {
            if let Ok(mut g) = state.lock() {
                *g = s;
            }
            ctx.request_repaint();
        };
        set(first);
        std::thread::spawn(move || set(job()));
    }

    /// `quiet`: a check at the start of the program, whose failure is not shown.
    pub fn check(&self, ctx: &egui::Context, quiet: bool) {
        self.run(
            ctx,
            if quiet { State::Idle } else { State::Checking },
            move || {
                let found = pc_media::http::redirect_target(update::LATEST_RELEASE_URL)
                    .and_then(|l| update::newer_release(&l, &current_version()));
                match found {
                    Ok(Some(r)) => State::Available(r),
                    Ok(None) => State::UpToDate,
                    Err(_) if quiet => State::Idle,
                    Err(e) => State::Failed(format!("Could not check for updates: {e:#}")),
                }
            },
        );
    }

    pub fn install(&self, ctx: &egui::Context, r: Release) {
        let quit = self.quit.clone();
        self.run(
            ctx,
            State::Downloading(r.version.clone()),
            move || match download_and_start(&r) {
                Ok(()) => {
                    quit.store(true, Ordering::SeqCst);
                    State::Idle
                }
                Err(e) => State::Failed(format!("Update failed: {e:#}")),
            },
        );
    }
}

fn download_and_start(r: &Release) -> anyhow::Result<()> {
    let binary = "application/octet-stream";
    let sums = pc_media::http::get(&r.sums_url(), binary)?;
    let (installer, expected) = update::installer_in_sums(&String::from_utf8_lossy(&sums))
        .context("SHA256SUMS.txt does not list an installer")?;
    let data = pc_media::http::get(&update::asset_url(&r.tag, &installer), binary)?;
    if update::sha256_hex(&data) != expected {
        anyhow::bail!("the download is damaged (checksum does not match), nothing was installed");
    }
    // only a plain file name from the release, never a path
    let name = std::path::Path::new(&installer)
        .file_name()
        .context("bad installer name")?;
    let dir = std::env::temp_dir().join("PlayCraft-update");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, &data).context("cannot save the installer")?;
    pc_media::front::start_in_front(&path, std::time::Duration::from_secs(20))
        .context("cannot start the installer")
}
