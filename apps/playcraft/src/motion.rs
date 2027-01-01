//! Motion of the Flow look: a mark glides to its new place, a new page fades in, and all of
//! it starts fast and ends softly. In every other look, and when animations are off in
//! Windows, everything is at its place at once. Nothing here decides where something ends up.

use eframe::egui::{Context, Id};

/// Seconds a mark or a page is on its way.
const TIME: f64 = 0.25;

/// Way from 0 to 1: fast at first, then slower and slower.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(5)
}

/// Flow is chosen and Windows shows animations.
pub fn on() -> bool {
    crate::palette::is_flow() && allowed()
}

fn allowed() -> bool {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let mut on = BOOL(1);
        let _ = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(std::ptr::from_mut(&mut on).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        on.as_bool()
    })
}

/// How strongly something under the pointer shows it, 0 to 1. The colour comes and goes
/// softly in Flow and at once elsewhere.
pub fn under(ctx: &Context, id: Id, over: bool) -> f32 {
    if !on() {
        return f32::from(u8::from(over));
    }
    let t = ctx.animate_bool_with_time(id.with("under"), over, 0.15);
    t * t * (3.0 - 2.0 * t)
}

/// How far something is there that was just opened, 0 to 1: every time anew.
pub fn opened(ctx: &Context, id: Id) -> f32 {
    opened_if(ctx, id, on())
}

fn opened_if(ctx: &Context, id: Id, on: bool) -> f32 {
    let (now, pass) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let start = match ctx.data(|d| d.get_temp::<(u64, f64)>(id)) {
        Some((last, start)) if last + 1 >= pass => start,
        _ => now,
    };
    ctx.data_mut(|d| d.insert_temp(id, (pass, start)));
    if on && now - start < TIME {
        ctx.request_repaint();
        ease(((now - start) / TIME) as f32)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    /// One frame at this time.
    fn frame<R>(ctx: &Context, time: f64, mut f: impl FnMut(&Context) -> R) -> R {
        let mut out = None;
        let input = RawInput {
            time: Some(time),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| out = Some(f(ctx)));
        out.expect("the frame ran")
    }

    #[test]
    fn a_dialog_fades_in_every_time_it_opens() {
        let ctx = Context::default();
        let at = |time: f64, there: bool| {
            frame(&ctx, time, |ctx| {
                if there {
                    opened_if(ctx, Id::new("dialog"), true)
                } else {
                    -1.0
                }
            })
        };
        for start in [1.0, 5.0] {
            assert_eq!(at(start, true), 0.0);
            let half = at(start + 0.1, true);
            assert!(0.0 < half && half < 1.0);
            assert_eq!(at(start + 0.3, true), 1.0);
            at(start + 1.0, false);
            at(start + 1.1, false);
        }
    }
}
