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
}
