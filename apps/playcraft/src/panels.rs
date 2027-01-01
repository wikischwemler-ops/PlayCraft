//! Start page, playlist, menus and dialogs.

use crate::app::{App, Dialog};
use crate::palette::{self, Mode};
use crate::theme::{self, Icon};
use crate::updater::{State as Update, VERSION};
use crate::visual::{animate, paint_bars};
use eframe::egui::{self, popup, Align2, FontId, Pos2, Rect, Response, RichText, Sense, Ui, Vec2};
use pc_core::playlist::{file_name, is_audio, Kind};
use pc_core::sound::{BANDS, MAX_GAIN, PRESETS};
use pc_core::time::clock;
use pc_core::view::View;
use std::path::{Path, PathBuf};

/// Opens above its button and closes with a click outside, or on an entry.
fn menu(ui: &Ui, button: &Response, width: f32, body: impl FnOnce(&mut Ui)) {
    menu_at(ui, button, width, egui::AboveOrBelow::Above, body);
}

fn menu_at(
    ui: &Ui,
    button: &Response,
    width: f32,
    side: egui::AboveOrBelow,
    body: impl FnOnce(&mut Ui),
) {
    let id = button.id.with("menu");
    if button.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    popup::popup_above_or_below_widget(
        ui,
        id,
        button,
        side,
        popup::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_min_width(width);
            ui.spacing_mut().item_spacing.y = 2.0;
            body(ui);
        },
    );
}

/// A menu line; closes the menu when chosen.
fn entry(ui: &mut Ui, text: &str, keys: &str, checked: bool) -> bool {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, 5.0, theme::hover());
    }
    let mut left = r.left_center() + Vec2::new(10.0, 0.0);
    if checked {
        ui.painter()
            .circle_filled(left + Vec2::new(2.0, 0.0), 3.5, theme::accent());
    }
    left.x += 14.0;
    let clip = ui.painter().with_clip_rect(r.shrink(2.0));
    clip.text(
        left,
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(14.0),
        theme::text(),
    );
    ui.painter().text(
        r.right_center() - Vec2::new(10.0, 0.0),
        Align2::RIGHT_CENTER,
        keys,
        FontId::proportional(13.0),
        theme::muted(),
    );
    if resp.clicked() {
        ui.memory_mut(|m| m.close_popup());
    }
    resp.clicked()
}

pub fn more_menu(app: &mut App, ui: &Ui, button: &Response, with_design: bool) {
    let ctx = ui.ctx().clone();
    menu(ui, button, 290.0, |ui| {
        if let Update::Available(r) = app.updater.state() {
            if entry(ui, &format!("Update to version {}", r.version), "", true) {
                app.dialog = Some(Dialog::Update);
            }
            ui.separator();
        }
        if entry(ui, "Open files...", "Ctrl+O", false) {
            app.pick_files(&ctx, false);
        }
        if entry(ui, "Play a folder...", "Ctrl+Shift+O", false) {
            app.pick_folder(&ctx);
        }
        ui.separator();
        let song = app.is_song();
        if !song && entry(ui, "Fill window, no black bars", "", false) {
            if let Some(p) = app.picture_size() {
                let r = ctx.available_rect();
                app.view = View::fill((r.width(), r.height()), p);
            }
        }
        if !song && entry(ui, "Fit whole picture", "0", app.view.is_reset()) {
            app.view = View::default();
        }
        if !song && entry(ui, "Rotate 90 degrees", "R", app.turns != 0) {
            app.turns = (app.turns + 1) % 4;
            app.view = View::default();
        }
        if song && entry(ui, "Large cover", "Shift+V", app.cfg.large_cover) {
            app.toggle_cover();
        }
        if entry(ui, "Equalizer...", "Ctrl+E", app.cfg.equalizer_on) {
            app.dialog = Some(Dialog::Equalizer);
        }
        ui.separator();
        if entry(ui, "Reverse wheel direction", "", app.cfg.wheel_reversed) {
            app.cfg.wheel_reversed = !app.cfg.wheel_reversed;
        }
        if entry(ui, "Go on where a video was left", "", app.cfg.go_on) {
            app.toggle_go_on();
        }
        if entry(ui, "Decode on the graphics card", "", app.cfg.hardware) {
            app.cfg.hardware = !app.cfg.hardware;
            app.note("Used from the next video on");
        }
        if with_design && entry(ui, "Design...", "", false) {
            app.dialog = Some(Dialog::Design);
        }
        if entry(ui, "Check for updates at start", "", app.cfg.check_updates) {
            app.cfg.check_updates = !app.cfg.check_updates;
        }
        ui.separator();
        if entry(ui, "Show in folder", "", false) {
            if let Some(p) = app.list.current() {
                crate::platform::show_in_folder(p);
            }
        }
        if entry(ui, "Analysis", "A", app.analysis_shown()) {
            app.toggle_analysis(&ctx);
        }
        if entry(ui, "Properties...", "Ctrl+I", false) {
            app.dialog = Some(Dialog::Properties);
        }
        if entry(ui, "Keyboard and mouse...", "F1", false) {
            app.dialog = Some(Dialog::Shortcuts);
        }
        if entry(ui, "Check for updates...", "", false) {
            app.updater.check(&ctx, false);
            app.dialog = Some(Dialog::Update);
        }
        if entry(ui, "About PlayCraft", "", false) {
            app.dialog = Some(Dialog::About);
        }
    });
}

/// The menu of the button "Design"; it stays open, the window behind it shows the choice.
pub fn design_menu(app: &mut App, ui: &Ui, button: &Response, side: egui::AboveOrBelow) {
    let button = button
        .clone()
        .on_hover_text("Light or dark and the colours (F12: next design)");
    menu_at(ui, &button, 300.0, side, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        design(app, ui);
    });
}

/// F12: the next design, shown at once.
pub fn next_design(app: &mut App, ctx: &egui::Context) {
    let p = &palette::ALL[(palette::index(&app.cfg.theme) + 1) % palette::ALL.len()];
    app.cfg.theme = p.id.into();
    theme::choose(ctx, Mode::from_id(&app.cfg.mode), &app.cfg.theme);
    app.note(format!("Design: {}", p.name));
}

/// Light or dark, and the colours.
fn design(app: &mut App, ui: &mut Ui) {
    let (mut mode, mut at) = (Mode::from_id(&app.cfg.mode), palette::index(&app.cfg.theme));
    let before = (mode, at);
    ui.horizontal(|ui| {
        for m in Mode::ALL {
            let name = match m {
                Mode::Light => "Light",
                Mode::Dark => "Dark",
                Mode::System => "Like Windows",
            };
            if theme::design_mark(ui, mode == m, name).clicked() {
                mode = m;
            }
        }
    });
    ui.separator();
    // Two columns, so that the window stays lower than a small one.
    let half = palette::ALL.len().div_ceil(2);
    egui::Grid::new("designs")
        .num_columns(2)
        .spacing([18.0, 4.0])
        .show(ui, |ui| {
            for i in 0..half {
                for i in [i, i + half] {
                    if let Some(p) = palette::ALL.get(i) {
                        if theme::design_mark(ui, at == i, p.name).clicked() {
                            at = i;
                        }
                    }
                }
                ui.end_row();
            }
        });
    ui.separator();
    if theme::design_next(ui, "Next design").clicked() {
        at = (at + 1) % palette::ALL.len();
    }
    if before != (mode, at) {
        app.cfg.mode = mode.id().into();
        app.cfg.theme = palette::ALL[at].id.into();
        theme::choose(ui.ctx(), mode, &app.cfg.theme);
    }
}

pub fn subtitle_menu(app: &mut App, ui: &Ui, button: &Response) {
    let ctx = ui.ctx().clone();
    menu(ui, button, 280.0, |ui| {
        ui.label(RichText::new("Subtitles").color(theme::muted()).small());
        if entry(ui, "Off", "", app.subtitle.is_none()) {
            app.load_subtitle(None);
        }
        for f in app.subtitle_files.clone() {
            if entry(ui, &file_name(&f), "", app.subtitle.as_ref() == Some(&f)) {
                app.load_subtitle(Some(f));
            }
        }
        if entry(ui, "Choose a subtitle file...", "", false) {
            app.pick_subtitle(&ctx);
        }
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label("Text size");
            let v = (app.cfg.subtitle_size - 0.5) / 2.0;
            let (_, new) = theme::slider(ui, 140.0, v, &[0.25], "Subtitle size");
            if let Some(n) = new {
                app.cfg.subtitle_size = 0.5 + n * 2.0;
            }
        });
        ui.separator();
        ui.label(RichText::new("Sound track").color(theme::muted()).small());
        let (tracks, current) = app.engine.as_ref().map(|e| e.tracks()).unwrap_or_default();
        if tracks.is_empty() {
            ui.label("    This video has no sound");
        }
        for (id, name) in tracks {
            if entry(ui, &name, "", current == Some(id)) {
                if let Some(e) = &app.engine {
                    e.set_track(id);
                }
            }
        }
        if let Some(m) = app.engine.as_ref().and_then(|e| e.sound_error()) {
            ui.colored_label(theme::danger(), m);
        }
    });
}

pub fn playlist(app: &mut App, ctx: &egui::Context) {
    egui::SidePanel::right("playlist")
        .default_width(290.0)
        .width_range(200.0..=520.0)
        .frame(
            egui::Frame::NONE
                .fill(theme::bar())
                .inner_margin(egui::Margin::same(10)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Playlist").font(theme::strong(16.0)));
                ui.label(RichText::new(app.list.items().len().to_string()).color(theme::muted()));
            });
            ui.horizontal(|ui| {
                if ui.button("Play folder...").clicked() {
                    app.pick_folder(ctx);
                }
                if ui.button("Add files...").clicked() {
                    app.pick_files(ctx, true);
                }
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("folders")
                .max_height((ui.available_height() * 0.45).max(90.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    folders(app, ui, Kind::Music, 14.0);
                    ui.add_space(6.0);
                    folders(app, ui, Kind::Video, 14.0);
                });
            ui.add_space(6.0);
            ui.label(RichText::new("Files").color(theme::muted()));
            let current = app.list.current_index();
            let n = app.list.items().len();
            let mut play = None;
            let mut remove = None;
            let mut shift = None;
            let mut copy = None;
            ui.spacing_mut().item_spacing.y = 2.0;
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show_rows(ui, 32.0, n, |ui, rows| {
                    for i in rows {
                        let path = &app.list.items()[i].clone();
                        let song = is_audio(path);
                        let (mut name, mut length) = (file_name(path), 0.0);
                        if song {
                            name = app.music.title(path);
                            if let Some(t) = app.music.tags(path) {
                                length = t.seconds;
                                if !t.artist.is_empty() {
                                    name = format!("{name} - {}", t.artist);
                                }
                            }
                        }
                        let name = &name;
                        let (r, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 32.0),
                            Sense::click(),
                        );
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
                        });
                        let now = current == Some(i);
                        // the column in front of the name copies it
                        let front = Rect::from_min_size(r.min, Vec2::new(28.0, r.height()));
                        let c = ui
                            .interact(front, resp.id.with("copy"), Sense::click())
                            .on_hover_text("Copy the file name");
                        c.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                format!("Copy the file name of {name}"),
                            )
                        });
                        if c.clicked() {
                            copy = Some(whole_name(path));
                        }
                        let hovered = resp.hovered() || c.hovered();
                        if now {
                            ui.painter().rect_filled(r, 6.0, theme::deep());
                        } else if hovered {
                            ui.painter().rect_filled(r, 6.0, theme::raised());
                        }
                        let col = if now { theme::accent() } else { theme::text() };
                        // the mark of the playing file makes room under the mouse
                        let (icon, size, tint) = if now && !hovered {
                            (Icon::Play, 12.0, col)
                        } else if c.hovered() {
                            (Icon::Copy, 15.0, theme::accent())
                        } else {
                            (Icon::Copy, 15.0, theme::muted())
                        };
                        theme::paint(ui.painter(), icon, front.center(), size, tint);
                        let mut room = r.shrink2(Vec2::new(6.0, 0.0));
                        if length > 0.0 {
                            let t = ui.painter().text(
                                r.right_center() - Vec2::new(8.0, 0.0),
                                Align2::RIGHT_CENTER,
                                short_clock(length),
                                FontId::proportional(13.0),
                                theme::muted(),
                            );
                            room.max.x = t.left() - 8.0;
                        }
                        ui.painter().with_clip_rect(room).text(
                            r.left_center() + Vec2::new(28.0, 0.0),
                            Align2::LEFT_CENTER,
                            name,
                            FontId::proportional(14.0),
                            col,
                        );
                        if resp.clicked() {
                            play = Some(i);
                        }
                        let resp = resp.on_hover_text(file_name(path));
                        resp.context_menu(|ui| {
                            if ui.button("Play").clicked() {
                                play = Some(i);
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(i > 0, egui::Button::new("Move up"))
                                .clicked()
                            {
                                shift = Some((i, i - 1));
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(i + 1 < n, egui::Button::new("Move down"))
                                .clicked()
                            {
                                shift = Some((i, i + 1));
                                ui.close_menu();
                            }
                            if ui.button("Copy file name").clicked() {
                                copy = Some(whole_name(path));
                                ui.close_menu();
                            }
                            if ui.button("Show in folder").clicked() {
                                crate::platform::show_in_folder(path);
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(!now, egui::Button::new("Remove from playlist"))
                                .on_hover_text("The file itself stays")
                                .clicked()
                            {
                                remove = Some(i);
                                ui.close_menu();
                            }
                        });
                    }
                });
            if let Some(name) = copy {
                app.note("File name copied");
                ctx.copy_text(name);
            }
            if let Some((a, b)) = shift {
                app.list.move_item(a, b);
            }
            if let Some(i) = remove {
                app.list.remove(i);
            }
            if let Some(i) = play {
                app.list.select(i);
                app.chosen = true;
                app.open_current(ctx, true);
            }
        });
}

/// File name with its ending.
fn whole_name(p: &Path) -> String {
    p.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// `3:05`, and `1:02:03` from an hour on.
fn short_clock(t: f64) -> String {
    let s = t.round() as u64;
    if s >= 3600 {
        clock(t)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn home(app: &mut App, ctx: &egui::Context) {
    let mut open: Option<PathBuf> = None;
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(theme::bg())
                .inner_margin(egui::Margin::symmetric(40, 30)),
        )
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Image::new(&logo(ui.ctx())).fit_to_exact_size(Vec2::splat(64.0)),
                        );
                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new("PlayCraft").font(theme::strong(30.0)));
                            ui.label(
                                RichText::new(
                                    "Videos and music: open files or play a whole folder.",
                                )
                                .color(theme::muted()),
                            );
                        });
                        let right = egui::Layout::right_to_left(egui::Align::TOP);
                        ui.with_layout(right, |ui| {
                            let b = ui.button("Design");
                            design_menu(app, ui, &b, egui::AboveOrBelow::Below);
                        });
                    });
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        let main = egui::Button::new(
                            RichText::new("Open files")
                                .font(theme::strong(15.0))
                                .color(theme::on_accent()),
                        )
                        .fill(theme::accent())
                        .min_size(Vec2::new(150.0, 42.0));
                        if ui.add(main).on_hover_text("Ctrl+O").clicked() {
                            app.pick_files(ctx, false);
                        }
                        let b = egui::Button::new(
                            RichText::new("Play a folder").font(theme::strong(15.0)),
                        )
                        .min_size(Vec2::new(150.0, 42.0));
                        if ui.add(b).on_hover_text("Ctrl+Shift+O").clicked() {
                            app.pick_folder(ctx);
                        }
                        if app.engine.is_some() {
                            let b = egui::Button::new(
                                RichText::new("Back to the player").font(theme::strong(15.0)),
                            )
                            .min_size(Vec2::new(150.0, 42.0));
                            if ui.add(b).clicked() {
                                app.home = false;
                            }
                        }
                        if let Update::Available(r) = app.updater.state() {
                            if ui
                                .link(format!("Version {} is available", r.version))
                                .clicked()
                            {
                                app.dialog = Some(Dialog::Update);
                            }
                        }
                    });
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let title = |ui: &mut Ui, t: &str| {
                        ui.add_space(24.0);
                        ui.label(RichText::new(t).font(theme::strong(16.0)));
                        ui.add_space(6.0);
                    };
                    for kind in [Kind::Music, Kind::Video] {
                        ui.add_space(20.0);
                        folders(app, ui, kind, 16.0);
                    }
                    if !app.cfg.recent_files.is_empty() {
                        title(ui, "Recent files");
                        for p in app.cfg.recent_files.clone() {
                            let icon = if is_audio(&p) { Icon::Note } else { Icon::Film };
                            match recent(ui, icon, &p, false) {
                                Some(Pick::Remove) => app.cfg.recent_files.retain(|x| *x != p),
                                Some(_) => open = Some(p),
                                None => {}
                            }
                        }
                        ui.add_space(12.0);
                        if ui.link("Clear the recent files").clicked() {
                            app.cfg.recent_files.clear();
                        }
                    }
                });
        });
    if let Some(p) = open {
        if p.exists() {
            app.open_paths(ctx, vec![p]);
        } else {
            app.note("This file is not there any more");
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Open,
    Add,
    Remove,
}

/// A remembered folder or video, with a cross to take it out of the list.
fn recent(ui: &mut Ui, icon: Icon, p: &Path, now: bool) -> Option<Pick> {
    let (r, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().min(760.0), 32.0),
        Sense::click(),
    );
    let name = file_name(p);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    let cross = egui::Rect::from_min_max(Pos2::new(r.right() - 32.0, r.top()), r.max);
    let del = ui.interact(cross, resp.id.with("remove"), Sense::click());
    let tip = format!("Remove {name} from this list, the files stay");
    del.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &tip));
    if now {
        ui.painter().rect_filled(r, 6.0, theme::deep());
    } else if resp.hovered() || resp.has_focus() || del.hovered() {
        ui.painter().rect_filled(r, 6.0, theme::raised());
    }
    let col = if now { theme::accent() } else { theme::text() };
    let at = r.left_center() + Vec2::new(16.0, 0.0);
    theme::paint(
        ui.painter(),
        icon,
        at,
        17.0,
        if now { col } else { theme::muted() },
    );
    let text = egui::Rect::from_min_max(r.min, cross.left_bottom());
    let clip = ui.painter().with_clip_rect(text);
    let used = clip.text(
        r.left_center() + Vec2::new(34.0, 0.0),
        Align2::LEFT_CENTER,
        &name,
        FontId::proportional(14.0),
        col,
    );
    // the narrow list beside the video has room for names only, see the tooltip
    if let Some(dir) = p.parent().filter(|_| r.width() > 520.0) {
        clip.text(
            Pos2::new(used.right() + 12.0, r.center().y),
            Align2::LEFT_CENTER,
            dir.display().to_string(),
            FontId::proportional(13.0),
            theme::muted(),
        );
    }
    let stroke = egui::Stroke::new(
        1.6_f32,
        if del.hovered() {
            theme::danger()
        } else {
            theme::muted()
        },
    );
    let (c, d) = (cross.center(), 4.0);
    for s in [-1.0, 1.0] {
        ui.painter()
            .line_segment([c + Vec2::new(-d, -d * s), c + Vec2::new(d, d * s)], stroke);
    }
    let mut pick = resp.clicked().then_some(Pick::Open);
    if del.clicked() {
        pick = Some(Pick::Remove);
    }
    del.on_hover_text(tip);
    let resp = resp.on_hover_text(p.display().to_string());
    resp.context_menu(|ui| {
        let folder = icon == Icon::Folder;
        for (text, what, there) in [
            ("Play", Pick::Open, true),
            ("Add to the playlist", Pick::Add, folder),
            ("Remove from this list", Pick::Remove, true),
        ] {
            if there && ui.button(text).clicked() {
                pick = Some(what);
                ui.close_menu();
            }
        }
    });
    pick
}

/// The folders of one kind, with buttons to play them all and to add more. They
/// stay until the user removes them.
fn folders(app: &mut App, ui: &mut Ui, kind: Kind, size: f32) {
    let ctx = ui.ctx().clone();
    let (name, play, add) = match kind {
        Kind::Music => (
            "Music folders",
            "Play all music folders",
            "Add music folders, several at once if you like",
        ),
        Kind::Video => (
            "Video folders",
            "Play all video folders",
            "Add video folders, several at once if you like",
        ),
    };
    let list = app.cfg.folders(kind).clone();
    let width = ui.available_width().min(760.0);
    ui.allocate_ui(Vec2::new(width, 36.0), |ui| {
        ui.set_width(width);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if theme::icon_button(ui, Icon::Plus, add, false, true).clicked() {
                app.pick_to_keep(&ctx, kind);
            }
            if theme::icon_button(ui, Icon::Play, play, false, !list.is_empty()).clicked() {
                app.play_folders(&ctx, kind, &list);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let t = RichText::new(name);
                ui.label(if size > 15.0 {
                    t.font(theme::strong(size))
                } else {
                    t.color(theme::muted())
                });
            });
        });
    });
    if list.is_empty() {
        ui.label(RichText::new("None yet, add some with +").color(theme::muted()));
    }
    let mut done = None;
    for p in &list {
        let now = !app.home && app.current_folder(kind) == Some(p);
        let what = ui.push_id(kind == Kind::Music, |ui| recent(ui, Icon::Folder, p, now));
        if let Some(what) = what.inner {
            done = Some((p, what));
        }
    }
    match done {
        Some((p, Pick::Open)) => app.play_folders(&ctx, kind, std::slice::from_ref(p)),
        Some((p, Pick::Add)) => app.add_folder(&ctx, kind, p),
        Some((p, Pick::Remove)) => app.cfg.folders_mut(kind).retain(|x| x != p),
        None => {}
    }
}

fn logo(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("logo");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([160, 160], &crate::icon::rgba(160));
    let t = ctx.load_texture("logo", img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

pub fn dialogs(app: &mut App, ctx: &egui::Context) {
    let Some(d) = app.dialog else { return };
    let title = match d {
        Dialog::Equalizer => "Equalizer",
        Dialog::Properties => "Properties",
        Dialog::Shortcuts => "Keyboard and mouse",
        Dialog::Design => "Design",
        Dialog::Update => "Update",
        Dialog::About => "About PlayCraft",
    };
    let mut open = true;
    egui::Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(egui::Frame::window(&ctx.style()).inner_margin(14))
        .show(ctx, |ui| {
            let there = crate::motion::opened(ctx, egui::Id::new(("dialog", title)));
            ui.multiply_opacity(there);
            match d {
                Dialog::Equalizer => equalizer(app, ui),
                Dialog::Properties => properties(app, ui),
                Dialog::Shortcuts => shortcuts(ui),
                Dialog::Design => design(app, ui),
                Dialog::Update => update(app, ui),
                Dialog::About => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Image::new(&logo(ctx)).fit_to_exact_size(Vec2::splat(56.0)));
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("PlayCraft {VERSION}"))
                                    .font(theme::strong(18.0)),
                            );
                            ui.label(
                            "A fast player for videos and music on Windows 11, written in Rust.",
                        );
                            ui.label(
                            RichText::new(
                                "MIT License. Licences of the parts used: THIRD-PARTY-LICENSES.txt",
                            )
                            .color(theme::muted()),
                        );
                        });
                    });
                }
            }
        });
    if !open {
        app.dialog = None;
    }
}

fn equalizer(app: &mut App, ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.widgets.inactive.bg_fill = theme::line();
    v.slider_trailing_fill = true;
    let before = (app.cfg.equalizer_on, app.cfg.equalizer);
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.cfg.equalizer_on, "On");
        let name = PRESETS
            .iter()
            .find(|p| p.1 == app.cfg.equalizer)
            .map_or("Custom", |p| p.0);
        egui::ComboBox::from_id_salt("preset")
            .width(160.0)
            .selected_text(name)
            .show_ui(ui, |ui| {
                for (n, g) in PRESETS {
                    if ui.selectable_label(*n == name, *n).clicked() {
                        app.cfg.equalizer = *g;
                        app.cfg.equalizer_on = true;
                    }
                }
            });
    });
    ui.add_space(6.0);
    // what is heard now, each bar above the slider that changes it
    let (strip, _) = ui.allocate_exact_size(Vec2::new(200.0, 70.0), Sense::hover());
    let mut middle = Vec::new();
    ui.horizontal(|ui| {
        for (g, hz) in app.cfg.equalizer.iter_mut().zip(BANDS) {
            ui.vertical(|ui| {
                ui.set_width(40.0);
                ui.label(RichText::new(format!("{g:+.0}")).small());
                let s = egui::Slider::new(g, -MAX_GAIN..=MAX_GAIN)
                    .vertical()
                    .show_value(false)
                    .step_by(0.5);
                let s = ui.add(s);
                middle.push(s.rect.center().x);
                if s.changed() {
                    app.cfg.equalizer_on = true;
                }
                let name = if hz >= 1000.0 {
                    format!("{}k", hz / 1000.0)
                } else {
                    hz.to_string()
                };
                ui.label(RichText::new(name).small().color(theme::muted()));
            });
        }
    });
    if let (Some(a), Some(b)) = (middle.first(), middle.last()) {
        let half = (b - a) / 18.0;
        let r = egui::Rect::from_min_max(
            Pos2::new(a - half, strip.top()),
            Pos2::new(b + half, strip.bottom()),
        );
        let dt = ui.input(|i| i.stable_dt);
        if animate(&mut app.music.small_bars, app.engine.as_ref(), 40, dt) {
            ui.ctx().request_repaint();
        }
        paint_bars(ui.painter(), r, &app.music.small_bars, 0.3);
    }
    if before != (app.cfg.equalizer_on, app.cfg.equalizer) {
        app.apply_sound();
    }
}

fn table(ui: &mut Ui, id: &str, rows: &[(&str, String)]) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([24.0, 6.0])
        .show(ui, |ui| {
            for (k, v) in rows {
                ui.label(RichText::new(*k).color(theme::muted()));
                ui.add(egui::Label::new(v).wrap_mode(egui::TextWrapMode::Extend));
                ui.end_row();
            }
        });
}

fn properties(app: &mut App, ui: &mut Ui) {
    let (Some(p), Some(i)) = (app.list.current(), app.info.clone()) else {
        ui.label("No file is open.");
        return;
    };
    let bytes = std::fs::metadata(p).map_or(0, |m| m.len());
    let mut rows = vec![
        ("File", file_name(p)),
        (
            "Folder",
            p.parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
        ),
        ("Size", format!("{:.1} MB", bytes as f64 / 1e6)),
        ("Length", clock(i.duration)),
    ];
    if i.music {
        rows.push(("Sound format", i.codec.clone()));
        if let Some(t) = app
            .list
            .current()
            .cloned()
            .and_then(|p| app.music.tags(&p).cloned())
        {
            for (k, v) in [("Title", t.title), ("Artist", t.artist), ("Album", t.album)] {
                if !v.is_empty() {
                    rows.push((k, v));
                }
            }
        }
    } else {
        let deep = if i.ten_bit { ", 10 bit" } else { "" };
        let by = if i.hardware {
            "graphics card"
        } else {
            "processor"
        };
        rows.extend([
            (
                "Picture",
                format!("{:.0} x {:.0}{deep}", i.size.0, i.size.1),
            ),
            ("Frame rate", format!("{:.2} per second", i.fps)),
            ("Video format", i.codec.clone()),
            ("Decoded by", by.into()),
        ]);
    }
    if i.duration > 0.0 {
        rows.insert(
            4,
            (
                "Bit rate",
                if i.music {
                    format!("{:.0} kbit/s", bytes as f64 * 8.0 / i.duration / 1e3)
                } else {
                    format!("{:.1} Mbit/s", bytes as f64 * 8.0 / i.duration / 1e6)
                },
            ),
        );
    }
    if i.music {
        table(ui, "properties", &rows);
        return;
    }
    let tracks = app
        .engine
        .as_ref()
        .map(|e| e.tracks().0)
        .unwrap_or_default();
    let names: Vec<String> = tracks.into_iter().map(|t| t.1).collect();
    rows.push((
        "Sound",
        if names.is_empty() {
            "none".into()
        } else {
            names.join("; ")
        },
    ));
    table(ui, "properties", &rows);
}

fn shortcuts(ui: &mut Ui) {
    let rows = [
        ("Wheel over a paused video", "one picture back or forward"),
        (
            "Wheel over the timeline",
            "the same as over the video; music: one second",
        ),
        (
            "Pull with the wheel button",
            "paused: by pictures; playing and music: by seconds",
        ),
        ("Ctrl + wheel", "zoom at the mouse"),
        (
            "Wheel over a slider",
            "speed or volume by 0.01, with Shift by 0.1",
        ),
        ("Drag while zoomed", "move the picture"),
        (
            "Double-click",
            "video: reset the zoom, otherwise full screen",
        ),
        ("Wheel over a running video", "2 seconds back or forward"),
        ("Wheel over a cover", "volume"),
        ("Click, Space", "play or pause"),
        (", and .", "one picture (music: one second) back or forward"),
        ("Left / Right", "10 seconds back / 30 seconds forward"),
        ("Page Up / Page Down", "previous / next"),
        ("- / + / Backspace", "slower / faster / normal speed"),
        ("Up / Down / M", "louder / quieter / mute"),
        ("0 / R", "whole picture / rotate"),
        ("F12", "next design"),
        (
            "F / Ctrl+M / Ctrl+L",
            "full screen / mini player / playlist",
        ),
        (
            "Right click on the moving picture",
            "music: choose one of its looks",
        ),
        (
            "Shift+V",
            "music: large cover above the moving picture, or back",
        ),
        (
            "Pull, Ctrl + wheel, 0 on a look in 3D",
            "turn, zoom at the mouse, as at the start",
        ),
        ("A", "analysis: measured values and graphs"),
        (
            "Wheel over graphs of time",
            "zoom in time; with Shift in the frequencies",
        ),
        ("Drag, double-click there", "move, whole length again"),
        ("Ctrl+O / Ctrl+Shift+O", "open files / play a folder"),
    ]
    .map(|(a, b)| (a, b.to_string()));
    table(ui, "shortcuts", &rows);
}

fn update(app: &App, ui: &mut Ui) {
    ui.set_min_width(340.0);
    let ctx = ui.ctx().clone();
    ui.label(format!("Installed: version {VERSION}"));
    match app.updater.state() {
        Update::Idle | Update::Checking => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Looking for a newer version...");
            });
        }
        Update::UpToDate => {
            ui.label("PlayCraft is up to date.");
        }
        Update::Available(r) => {
            ui.label(format!("Version {} is available.", r.version));
            ui.label(
                RichText::new("PlayCraft downloads the installer, checks it and closes.")
                    .color(theme::muted()),
            );
            let b =
                egui::Button::new(RichText::new("Download and install").color(theme::on_accent()))
                    .fill(theme::accent());
            if ui.add(b).clicked() {
                app.updater.install(&ctx, r);
            }
        }
        Update::Downloading(v) => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Downloading version {v}..."));
            });
        }
        Update::Failed(m) => {
            ui.colored_label(theme::danger(), m);
            if ui.button("Try again").clicked() {
                app.updater.check(&ctx, false);
            }
        }
    }
}
