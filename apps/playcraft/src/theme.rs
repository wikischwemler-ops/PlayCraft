//! Colours, fonts and the painted controls.

use crate::palette::{self, Mode};
use eframe::egui::{
    self, epaint, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2,
};
use std::sync::Arc;

fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Between two colours: 0 = the first, 1 = the second.
fn mix(a: u32, b: u32, share: f32) -> Color32 {
    rgb(a).lerp_to_gamma(rgb(b), share)
}

/// Uses a theme from now on, for the title bar too.
pub fn choose(ctx: &egui::Context, mode: Mode, id: &str) {
    let dark = match mode {
        Mode::Light => false,
        Mode::Dark => true,
        Mode::System => ctx.system_theme() == Some(egui::Theme::Dark),
    };
    palette::choose(id, dark);
    let (wish, bar) = match mode {
        Mode::Light => (egui::ThemePreference::Light, egui::SystemTheme::Light),
        Mode::Dark => (egui::ThemePreference::Dark, egui::SystemTheme::Dark),
        Mode::System => (
            egui::ThemePreference::System,
            egui::SystemTheme::SystemDefault,
        ),
    };
    ctx.set_theme(wish);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(bar));
    apply(ctx);
}

/// Every frame: with "like Windows" take over a change of Windows.
pub fn follow(ctx: &egui::Context, mode: Mode, id: &str) {
    if mode == Mode::System && (ctx.system_theme() == Some(egui::Theme::Dark)) != palette::is_dark()
    {
        choose(ctx, mode, id);
    }
}

/// Colours of the controls, panels and windows.
#[rustfmt::skip]
mod colours {
    use super::*;
    pub fn bg() -> Color32 { rgb(palette::bg()) }
    pub fn bar() -> Color32 { rgb(palette::header()) }
    pub fn raised() -> Color32 { rgb(palette::surface2()) }
    pub fn hover() -> Color32 { mix(palette::surface2(), palette::line(), 0.9) }
    pub fn line() -> Color32 { rgb(palette::line()) }
    pub fn text() -> Color32 { rgb(palette::text()) }
    pub fn muted() -> Color32 { rgb(palette::muted()) }
    pub fn accent() -> Color32 { rgb(palette::accent()) }
    pub fn on_accent() -> Color32 { rgb(palette::on_accent()) }
    /// Behind something chosen.
    pub fn deep() -> Color32 { mix(palette::surface(), palette::accent(), 0.2) }
    pub fn danger() -> Color32 { rgb(palette::danger()) }
}
pub use colours::*;

/// The picture, the looks of the music and the graphs stay dark in every mode.
#[rustfmt::skip]
pub mod stage {
    use super::*;
    use crate::palette::dark;
    pub fn bg() -> Color32 { rgb(dark::bg()) }
    pub fn line() -> Color32 { mix(dark::line(), dark::muted(), 0.25) }
    pub fn text() -> Color32 { rgb(dark::text()) }
    pub fn muted() -> Color32 { rgb(dark::muted()) }
    pub fn accent() -> Color32 { rgb(dark::accent()) }
    pub fn deep() -> Color32 { mix(dark::surface(), dark::accent(), 0.2) }
    pub fn danger() -> Color32 { rgb(dark::danger()) }
}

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
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

fn apply(ctx: &egui::Context) {
    let mut v = if palette::is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = bg();
    v.window_fill = rgb(palette::surface());
    v.extreme_bg_color = rgb(palette::input());
    v.override_text_color = Some(text());
    v.hyperlink_color = accent();
    v.selection.bg_fill = accent().gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0_f32, accent());
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_stroke = Stroke::new(1.0_f32, line());
    v.popup_shadow = epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if palette::is_dark() { 110 } else { 50 }),
    };
    v.window_shadow = v.popup_shadow;
    let w = &mut v.widgets;
    for (s, fill, line) in [
        (&mut w.noninteractive, raised(), line()),
        (&mut w.inactive, raised(), line()),
        (&mut w.hovered, hover(), muted()),
        (&mut w.active, hover(), accent()),
        (&mut w.open, hover(), line()),
    ] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::new(1.0_f32, line);
        s.fg_stroke = Stroke::new(1.0_f32, text());
        s.corner_radius = CornerRadius::same(6);
        s.expansion = 0.0;
    }
    ctx.set_visuals_of(egui::Theme::Light, v.clone());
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
    let over = enabled && (resp.hovered() || resp.has_focus());
    let shown = crate::motion::under(ui.ctx(), resp.id, over);
    if shown > 0.0 {
        ui.painter()
            .rect_filled(r, 6.0, hover().gamma_multiply(shown));
    }
    let col = match (enabled, active) {
        (false, _) => line(),
        (true, true) => accent(),
        (true, false) => text(),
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
        .rect_filled(bar(track.left(), track.right()), 2.0, line());
    for m in marks {
        let mx = egui::lerp(track.x_range(), *m);
        ui.painter().line_segment(
            [Pos2::new(mx, y - 6.0), Pos2::new(mx, y + 6.0)],
            Stroke::new(1.0_f32, muted()),
        );
    }
    ui.painter()
        .rect_filled(bar(track.left(), x), 2.0, accent());
    let big = resp.hovered() || resp.dragged();
    ui.painter()
        .circle_filled(Pos2::new(x, y), if big { 7.0 } else { 6.0 }, text());
    let v = (resp.dragged() || resp.clicked())
        .then(|| resp.interact_pointer_pos())
        .flatten()
        .map(|p| ((p.x - track.left()) / track.width()).clamp(0.0, 1.0));
    (resp.on_hover_cursor(CursorIcon::PointingHand), v)
}

/// An entry of the menu "Design", drawn the same in all tools: a ring, with a dot when chosen.
pub fn design_mark(ui: &mut egui::Ui, on: bool, name: &str) -> egui::Response {
    ui.scope(|ui| {
        let ring = egui::Stroke::new(1.2_f32, ui.visuals().text_color().gamma_multiply(0.65));
        let dot = ui.visuals().hyperlink_color;
        let w = &mut ui.visuals_mut().widgets;
        for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active] {
            s.bg_fill = egui::Color32::TRANSPARENT;
            s.bg_stroke = ring;
        }
        let r = ui.radio(on, name);
        if on {
            let size = ui.spacing().icon_width;
            let middle = egui::pos2(r.rect.left() + size / 2.0, r.rect.center().y);
            ui.painter().circle_filled(middle, size / 4.0, dot);
        }
        r
    })
    .inner
}

/// The last entry of the menu "Design", plain like the others.
pub fn design_next(ui: &mut egui::Ui, name: &str) -> egui::Response {
    ui.scope(|ui| {
        let s = &mut ui.visuals_mut().widgets.inactive;
        s.weak_bg_fill = egui::Color32::TRANSPARENT;
        s.bg_stroke = egui::Stroke::NONE;
        let wide = egui::vec2(ui.available_width(), 0.0);
        ui.add(egui::Button::new(name).shortcut_text("F12").min_size(wide))
    })
    .inner
}
