//! Times as text.

/// `0:07:05` for whole seconds.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// `0:07:05.040`, shown while paused so single pictures can be told apart.
pub fn clock_ms(secs: f64) -> String {
    let ms = (secs.max(0.0) * 1000.0).round() as u64;
    format!("{}.{:03}", clock((ms / 1000) as f64), ms % 1000)
}

/// The value of a slider `steps` further, always on a whole step. `per_one` steps make 1,
/// so a round value such as 1.00 is never passed by.
pub fn slider_step(value: f64, steps: i32, per_one: f64) -> f64 {
    let now = value * per_one;
    let from = if steps > 0 {
        (now + 1e-4).floor()
    } else {
        (now - 1e-4).ceil()
    };
    (from + f64::from(steps)) / per_one
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(clock(0.0), "0:00:00");
        assert_eq!(clock(3725.9), "1:02:05");
        assert_eq!(clock_ms(5.0333), "0:00:05.033");
        assert_eq!(clock_ms(59.9996), "0:01:00.000");
        assert_eq!(clock_ms(-1.0), "0:00:00.000");
    }

    #[test]
    fn sliders_move_in_whole_steps() {
        for (from, steps, per_one, to) in [
            (1.0, 1, 100.0, 1.01),
            (1.0, -3, 100.0, 0.97),
            (0.97, 1, 10.0, 1.0),
            (1.03, -1, 10.0, 1.0),
            (1.0, 2, 10.0, 1.2),
            // stored with less accuracy
            (f64::from(0.8f32), 1, 100.0, 0.81),
            (f64::from(0.7f32), -1, 100.0, 0.69),
        ] {
            assert!(
                (slider_step(from, steps, per_one) - to).abs() < 1e-9,
                "{from}"
            );
        }
        let mut v = 0.1;
        for _ in 0..390 {
            v = slider_step(v, 1, 100.0);
        }
        assert_eq!(v, 4.0);
    }
}
