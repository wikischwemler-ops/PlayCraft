//! PlayCraft - a fast player for videos and music on Windows 11.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod app;
mod future;
mod icon;
mod motion;
mod music;
mod palette;
mod panels;
mod platform;
mod science;
mod stats;
mod theme;
#[cfg(feature = "uitest")]
mod uitest;
mod updater;
mod video;
mod visual;
mod wikihub;
mod window_fit;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    if wikihub::say_version() {
        return Ok(());
    }
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    // helper call of the installer build
    if args.first().is_some_and(|a| a == "--write-icon") {
        if let Some(Err(e)) = args.get(1).map(|p| icon::write_ico(p.as_ref())) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let files: Vec<PathBuf> = args
        .iter()
        .map(PathBuf::from)
        .map(|p| std::path::absolute(&p).unwrap_or(p))
        .collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PlayCraft")
            .with_inner_size(window_fit::SIZE)
            .with_min_inner_size(window_fit::LEAST_SIZE)
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: icon::rgba(64),
                width: 64,
                height: 64,
            })),
        centered: true,
        ..Default::default()
    };
    #[cfg(feature = "uitest")]
    let options = uitest::place(options);
    let result = eframe::run_native(
        "PlayCraft",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, files)))),
    );
    if result.is_ok() {
        platform::end_process();
    }
    result
}
