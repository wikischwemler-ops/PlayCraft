//! Colours, fonts and the painted controls.

use eframe::egui::{
    self, epaint, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(13, 20, 23);
pub const BAR: Color32 = Color32::from_rgb(20, 29, 33);
pub const RAISED: Color32 = Color32::from_rgb(31, 43, 48);
pub const HOVER: Color32 = Color32::from_rgb(44, 60, 66);
pub const LINE: Color32 = Color32::from_rgb(58, 76, 83);
pub const TEXT: Color32 = Color32::from_rgb(232, 240, 241);
pub const MUTED: Color32 = Color32::from_rgb(158, 178, 183);
pub const ACCENT: Color32 = Color32::from_rgb(95, 211, 188);
pub const DEEP: Color32 = Color32::from_rgb(20, 50, 59);
pub const DANGER: Color32 = Color32::from_rgb(244, 132, 112);

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("Fonts");
    let base = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (key, file, family) in [
        ("ui", "segoeui.ttf", FontFamily::Proportional),
        (
            "ui-strong",
            "seguisb.ttf",
            FontFamily::Name("strong".into()),
        ),
    ] {
        let mut list = base.clone();
        if let Ok(data) = std::fs::read(dir.join(file)) {
            fonts
                .font_data
                .insert(key.into(), Arc::new(FontData::from_owned(data)));
            list.insert(0, key.into());
        }
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
    ctx.options_mut(|o| {
        o.zoom_with_keyboard = false;
        o.theme_preference = egui::ThemePreference::Dark;
    });
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = RAISED;
    v.extreme_bg_color = BG;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgb(38, 96, 90);
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_stroke = Stroke::new(1.0_f32, LINE);
    v.popup_shadow = epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.window_shadow = v.popup_shadow;
    let w = &mut v.widgets;
    for (s, fill, line) in [
        (&mut w.noninteractive, RAISED, LINE),
        (&mut w.inactive, RAISED, LINE),
        (&mut w.hovered, HOVER, MUTED),
        (&mut w.active, HOVER, ACCENT),
        (&mut w.open, HOVER, LINE),
    ] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::new(1.0_f32, line);
        s.fg_stroke = Stroke::new(1.0_f32, TEXT);
        s.corner_radius = CornerRadius::same(6);
        s.expansion = 0.0;
    }
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = Vec2::new(10.0, 6.0);
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.interact_size.y = 28.0;
        for (k, size) in [
            (egui::TextStyle::Body, 14.0),
            (egui::TextStyle::Button, 14.0),
            (egui::TextStyle::Small, 13.0),
        ] {
            s.text_styles.insert(k, FontId::proportional(size));
        }
        s.text_styles.insert(egui::TextStyle::Heading, strong(18.0));
        s.interaction.tooltip_delay = 0.4;
    });
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Home,
    Shuffle,
    Previous,
    Back10,
    Play,
    Pause,
    Forward30,
    Next,
    Repeat,
    RepeatOne,
    Subtitles,
    Volume,
    Muted,
    List,
    Mini,
    Full,
    Window,
    More,
    Film,
    Folder,
    Note,
    Equalizer,
    Plus,
    Chart,
    Copy,
    Reset,
}

/// Paints an icon into a square of 24 x 24 units around `c`.
pub fn paint(p: &egui::Painter, icon: Icon, c: Pos2, size: f32, col: Color32) {
    let k = size / 24.0;
    let at = |x: f32, y: f32| c + Vec2::new(x - 12.0, y - 12.0) * k;
    let st = Stroke::new(1.7 * k, col);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|q| at(q.0, q.1)).collect(), st));
    };
    let closed = |pts: &[(f32, f32)]| {
        p.add(Shape::closed_line(
            pts.iter().map(|q| at(q.0, q.1)).collect(),
            st,
        ));
    };
    let solid = |pts: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(
            pts.iter().map(|q| at(q.0, q.1)).collect(),
            col,
            Stroke::NONE,
        ));
    };
    let arc = |cx: f32, cy: f32, r: f32, from: f32, to: f32| {
        let pts: Vec<(f32, f32)> = (0..=20)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / 20.0).to_radians();
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        line(&pts);
    };
    let label = |t: &str| {
        p.text(
            at(12.0, 13.2),
            egui::Align2::CENTER_CENTER,
            t,
            strong(8.5 * k),
            col,
        );
    };
    match icon {
        Icon::Home => {
            line(&[(3.5, 11.5), (12.0, 4.0), (20.5, 11.5)]);
            line(&[(6.0, 10.0), (6.0, 20.0), (18.0, 20.0), (18.0, 10.0)]);
        }
        Icon::Shuffle => {
            line(&[(3.0, 7.0), (7.5, 7.0), (15.0, 17.0), (20.0, 17.0)]);
            line(&[(3.0, 17.0), (7.5, 17.0), (9.6, 14.2)]);
            line(&[(12.6, 10.2), (15.0, 7.0), (20.0, 7.0)]);
            line(&[(17.5, 4.5), (20.5, 7.0), (17.5, 9.5)]);
            line(&[(17.5, 14.5), (20.5, 17.0), (17.5, 19.5)]);
        }
        Icon::Previous => {
            solid(&[(19.0, 5.5), (19.0, 18.5), (8.5, 12.0)]);
            line(&[(6.0, 5.5), (6.0, 18.5)]);
        }
        Icon::Next => {
            solid(&[(5.0, 5.5), (15.5, 12.0), (5.0, 18.5)]);
            line(&[(18.0, 5.5), (18.0, 18.5)]);
        }
        Icon::Play => solid(&[(7.5, 4.5), (19.5, 12.0), (7.5, 19.5)]),
        Icon::Pause => {
            solid(&[(6.5, 5.0), (10.0, 5.0), (10.0, 19.0), (6.5, 19.0)]);
            solid(&[(14.0, 5.0), (17.5, 5.0), (17.5, 19.0), (14.0, 19.0)]);
        }
        Icon::Back10 => {
            arc(12.0, 13.0, 8.5, -125.0, 205.0);
            line(&[(10.6, 2.6), (7.0, 6.0), (10.8, 8.8)]);
            label("10");
        }
        Icon::Reset => {
            arc(12.0, 13.0, 8.0, -125.0, 205.0);
            line(&[(10.6, 2.8), (7.0, 6.2), (10.8, 9.0)]);
            p.circle_filled(at(12.0, 13.0), 2.2 * k, col);
        }
        Icon::Forward30 => {
            arc(12.0, 13.0, 8.5, -55.0, -385.0);
            line(&[(13.4, 2.6), (17.0, 6.0), (13.2, 8.8)]);
            label("30");
        }
        Icon::Repeat | Icon::RepeatOne => {
            line(&[(4.0, 11.0), (4.0, 7.0), (19.5, 7.0)]);
            line(&[(20.0, 13.0), (20.0, 17.0), (4.5, 17.0)]);
            line(&[(16.8, 4.2), (19.8, 7.0), (16.8, 9.8)]);
            line(&[(7.2, 14.2), (4.2, 17.0), (7.2, 19.8)]);
            if icon == Icon::RepeatOne {
                p.text(
                    at(12.0, 12.0),
                    egui::Align2::CENTER_CENTER,
                    "1",
                    strong(9.0 * k),
                    col,
                );
            }
        }
        Icon::Subtitles => {
            closed(&[(3.0, 5.0), (21.0, 5.0), (21.0, 19.0), (3.0, 19.0)]);
            line(&[(6.5, 12.0), (11.0, 12.0)]);
            line(&[(13.5, 12.0), (17.5, 12.0)]);
            line(&[(6.5, 15.5), (14.0, 15.5)]);
        }
        Icon::Volume | Icon::Muted => {
            solid(&[(3.0, 9.0), (7.0, 9.0), (7.0, 15.0), (3.0, 15.0)]);
            solid(&[(7.0, 9.0), (12.0, 4.8), (12.0, 19.2), (7.0, 15.0)]);
            if icon == Icon::Volume {
                arc(12.0, 12.0, 4.2, -45.0, 45.0);
                arc(12.0, 12.0, 8.0, -45.0, 45.0);
            } else {
                line(&[(15.5, 9.0), (21.0, 15.0)]);
                line(&[(21.0, 9.0), (15.5, 15.0)]);
            }
        }
        Icon::List => {
            for y in [6.0, 12.0, 18.0] {
                line(&[(9.5, y), (20.0, y)]);
            }
            solid(&[(3.5, 8.5), (7.5, 12.0), (3.5, 15.5)]);
        }
        Icon::Mini => {
            line(&[
                (10.0, 18.5),
                (3.0, 18.5),
                (3.0, 5.0),
                (21.0, 5.0),
                (21.0, 10.0),
            ]);
            solid(&[(12.5, 13.0), (21.5, 13.0), (21.5, 19.5), (12.5, 19.5)]);
        }
        Icon::Full | Icon::Window => {
            for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let q = |x: f32, y: f32| (12.0 - sx * x, 12.0 - sy * y);
                if icon == Icon::Full {
                    line(&[q(8.0, 3.0), q(8.0, 8.0), q(3.0, 8.0)]);
                } else {
                    line(&[q(3.0, 8.0), q(3.0, 3.0), q(8.0, 3.0)]);
                }
            }
        }
        Icon::More => {
            for x in [5.0, 12.0, 19.0] {
                p.circle_filled(at(x, 12.0), 1.9 * k, col);
            }
        }
        Icon::Film => {
            closed(&[(3.0, 5.0), (21.0, 5.0), (21.0, 19.0), (3.0, 19.0)]);
            solid(&[(9.5, 8.0), (16.0, 12.0), (9.5, 16.0)]);
        }
        Icon::Chart => {
            line(&[(4.0, 4.0), (4.0, 20.0), (20.5, 20.0)]);
            line(&[(7.5, 15.5), (11.5, 9.5), (14.5, 13.0), (19.5, 6.0)]);
        }
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icon::Note => {
            line(&[(9.0, 17.0), (9.0, 5.5), (19.0, 3.5), (19.0, 15.0)]);
            line(&[(9.0, 8.5), (19.0, 6.5)]);
            p.circle_filled(at(6.6, 17.2), 2.6 * k, col);
            p.circle_filled(at(16.6, 15.2), 2.6 * k, col);
        }
        Icon::Equalizer => {
            for (x, y) in [(5.5, 14.5), (12.0, 8.0), (18.5, 12.5)] {
                line(&[(x, 4.0), (x, 20.0)]);
                p.circle_filled(at(x, y), 2.7 * k, col);
            }
        }
        Icon::Copy => {
            closed(&[(8.5, 8.5), (20.0, 8.5), (20.0, 21.0), (8.5, 21.0)]);
            line(&[
                (5.5, 15.5),
                (4.0, 15.5),
                (4.0, 3.0),
                (15.5, 3.0),
                (15.5, 5.5),
            ]);
        }
        Icon::Folder => closed(&[
            (3.0, 5.5),
            (9.5, 5.5),
            (11.5, 8.0),
            (21.0, 8.0),
            (21.0, 19.0),
            (3.0, 19.0),
        ]),
    }
}

pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, active: bool, enabled: bool) -> Response {
    sized_button(ui, (icon, 36.0), tip, active, enabled)
}

/// `icon_button` in another size.
pub fn sized_button(
    ui: &mut Ui,
    (icon, size): (Icon, f32),
    tip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let (r, resp) = ui.allocate_exact_size(
        Vec2::splat(size),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, tip));
    if enabled && (resp.hovered() || resp.has_focus()) {
        ui.painter().rect_filled(r, 6.0, HOVER);
    }
    let col = match (enabled, active) {
        (false, _) => LINE,
        (true, true) => ACCENT,
        (true, false) => TEXT,
    };
    paint(ui.painter(), icon, r.center(), size / 1.8, col);
    resp.on_hover_text(tip)
}

/// A thin slider. Returns the response and the wanted value from 0 to 1.
pub fn slider(
    ui: &mut Ui,
    width: f32,
    value: f32,
    marks: &[f32],
    name: &str,
) -> (Response, Option<f32>) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::slider(true, value as f64, name));
    let track = r.shrink2(Vec2::new(7.0, 0.0));
    let y = r.center().y;
    let x = egui::lerp(track.x_range(), value.clamp(0.0, 1.0));
    let bar = |a: f32, b: f32| Rect::from_min_max(Pos2::new(a, y - 2.0), Pos2::new(b, y + 2.0));
    ui.painter()
        .rect_filled(bar(track.left(), track.right()), 2.0, LINE);
    for m in marks {
        let mx = egui::lerp(track.x_range(), *m);
        ui.painter().line_segment(
            [Pos2::new(mx, y - 6.0), Pos2::new(mx, y + 6.0)],
            Stroke::new(1.0_f32, MUTED),
        );
    }
    ui.painter().rect_filled(bar(track.left(), x), 2.0, ACCENT);
    let big = resp.hovered() || resp.dragged();
    ui.painter()
        .circle_filled(Pos2::new(x, y), if big { 7.0 } else { 6.0 }, TEXT);
    let v = (resp.dragged() || resp.clicked())
        .then(|| resp.interact_pointer_pos())
        .flatten()
        .map(|p| ((p.x - track.left()) / track.width()).clamp(0.0, 1.0));
    (resp.on_hover_cursor(CursorIcon::PointingHand), v)
}
