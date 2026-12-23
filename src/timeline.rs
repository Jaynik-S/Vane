//! All times are seconds on the source timeline, even at non-unit playback speed.
pub const RATES: [f64; 10] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    In,
    Out,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Timeline {
    duration: f64,
    position: f64,
    start: f64,
    end: Option<f64>,
}

impl Timeline {
    pub fn set_duration(&mut self, seconds: f64) {
        if seconds.is_finite() && seconds > 0.0 {
            self.duration = seconds;
            self.position = self.position.min(seconds);
            if self.end.is_some_and(|t| t > seconds) {
                self.end = None;
            }
            if self.start >= self.end() {
                self.start = 0.0;
            }
        }
    }

    pub fn set_position(&mut self, seconds: f64) {
        if seconds.is_finite() {
            self.position = seconds.clamp(0.0, self.duration);
        }
    }

    pub fn duration(&self) -> f64 {
        self.duration
    }
    pub fn position(&self) -> f64 {
        self.position
    }
    pub fn start(&self) -> f64 {
        self.start
    }
    pub fn end(&self) -> f64 {
        self.end.unwrap_or(self.duration)
    }

    pub fn fraction(&self, time: f64) -> f64 {
        if self.duration == 0.0 {
            0.0
        } else {
            (time / self.duration).clamp(0.0, 1.0)
        }
    }

    pub fn clear_marks(&mut self) {
        self.start = 0.0;
        self.end = None;
    }

    pub fn ab_loop_bounds(&self) -> Option<(f64, f64)> {
        if self.duration > 0.0 && self.end() > self.start() {
            Some((self.start(), self.end()))
        } else {
            None
        }
    }

    pub fn mark(&mut self, edge: Edge, seconds: f64) -> bool {
        if !seconds.is_finite() || !(0.0..=self.duration).contains(&seconds) {
            return false;
        }
        match edge {
            Edge::In if seconds < self.end() => self.start = seconds,
            Edge::Out if seconds > self.start => self.end = Some(seconds),
            _ => return false,
        }
        true
    }

    pub fn drag_mark(&mut self, edge: Edge, seconds: f64) -> f64 {
        if !seconds.is_finite() || self.duration <= 0.0 {
            return match edge {
                Edge::In => self.start(),
                Edge::Out => self.end(),
            };
        }
        let gap = 0.01_f64.min(self.duration * 0.25);
        match edge {
            Edge::In => {
                let clamped = seconds.clamp(0.0, (self.end() - gap).max(0.0));
                if clamped < self.end() {
                    self.start = clamped;
                }
                self.start
            }
            Edge::Out => {
                let clamped = seconds.clamp((self.start + gap).min(self.duration), self.duration);
                if clamped > self.start {
                    self.end = Some(clamped);
                }
                self.end()
            }
        }
    }
}

pub fn step_rate(current: f64, up: bool) -> f64 {
    if up {
        RATES
            .into_iter()
            .find(|&r| r > current + 0.001)
            .unwrap_or(4.0)
    } else {
        RATES
            .into_iter()
            .rev()
            .find(|&r| r < current - 0.001)
            .unwrap_or(0.25)
    }
}

pub fn format_speed(rate: f64) -> String {
    let rounded = (rate * 100.0).round() / 100.0;
    let formatted = format!("{rounded:.2}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}×")
}

pub fn clock(seconds: f64, precise: bool) -> String {
    let ms = (seconds * 1000.0).round() as u64;
    let s = ms / 1000;
    let mut text = if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    };
    if precise {
        text.push_str(&format!(".{:03}", ms % 1000));
    }
    text
}

pub fn format_clip_length(seconds: f64) -> String {
    let clamped = if seconds.is_finite() {
        seconds.max(0.0)
    } else {
        0.0
    };
    let tenths = (clamped * 10.0).round() as u64;
    if tenths < 600 {
        format!("{}.{}s", tenths / 10, tenths % 10)
    } else if tenths < 36_000 {
        let mins = tenths / 600;
        let rem = tenths % 600;
        format!("{mins}m {}.{}s", rem / 10, rem % 10)
    } else {
        let total_secs = (tenths + 5) / 10;
        format!(
            "{}h {:02}m {:02}s",
            total_secs / 3600,
            total_secs / 60 % 60,
            total_secs % 60
        )
    }
}

pub fn format_trim_summary(time: Timeline) -> String {
    let start = time.start();
    let end = time.end();
    format!(
        "{} – {}  ·  {}",
        clock(start, true),
        clock(end, true),
        format_clip_length((end - start).max(0.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_and_missing_metadata() {
        let mut t = Timeline::default();
        assert_eq!(t.fraction(0.0), 0.0);
        assert!(!t.mark(Edge::Out, 0.0));
        t.set_duration(20.0);
        t.set_position(25.0);
        assert_eq!(t.position(), 20.0);
        t.set_position(-5.0);
        assert_eq!(t.position(), 0.0);
        t.set_duration(f64::NAN);
        assert_eq!(t.fraction(5.0), 0.25);
    }

    #[test]
    fn reversed_and_empty_ranges_never_replace_valid_marks() {
        let mut t = Timeline::default();
        t.set_duration(25.0);
        assert!(t.mark(Edge::Out, 15.0));
        assert!(t.mark(Edge::In, 10.0));
        assert!(!t.mark(Edge::In, 16.0));
        assert!(!t.mark(Edge::Out, 10.0));
        assert!(!t.mark(Edge::Out, f64::NAN));
        assert_eq!((t.start(), t.end()), (10.0, 15.0));
        t.set_duration(9.0);
        assert_eq!((t.start(), t.end()), (0.0, 9.0));
    }

    #[test]
    fn rate_steps_are_bounded() {
        assert_eq!(step_rate(3.0, true), 4.0);
        assert_eq!(step_rate(4.0, true), 4.0);
        assert_eq!(step_rate(0.25, false), 0.25);
        assert_eq!(step_rate(1.0, false), 0.75);
    }

    #[test]
    fn precision_and_hour_rollover() {
        assert_eq!(clock(62.125, true), "01:02.125");
        assert_eq!(clock(3599.9999, true), "1:00:00.000");
        assert_eq!(clock(7200.2, false), "2:00:00");
    }

    #[test]
    fn speed_formatting_strips_trailing_zeros() {
        assert_eq!(format_speed(1.0), "1×");
        assert_eq!(format_speed(1.0 + 0.1 + 0.1 + 0.1), "1.3×");
        assert_eq!(format_speed(1.25), "1.25×");
        assert_eq!(format_speed(2.5), "2.5×");
        assert_eq!(format_speed(4.0), "4×");
    }

    #[test]
    fn drag_mark_clamps_to_opposite_handle_and_bounds() {
        let mut t = Timeline::default();
        assert_eq!(t.drag_mark(Edge::In, 1.0), 0.0);
        assert_eq!(t.drag_mark(Edge::Out, 1.0), 0.0);

        t.set_duration(20.0);
        assert_eq!(t.drag_mark(Edge::Out, 15.0), 15.0);
        assert_eq!(t.drag_mark(Edge::In, 10.0), 10.0);

        // Dragging In past Out clamps just before Out
        assert!((t.drag_mark(Edge::In, 18.0) - 14.99).abs() < 1e-9);
        assert!(t.start() < t.end());

        // Dragging Out past In clamps just after In
        assert_eq!(t.drag_mark(Edge::In, 5.0), 5.0);
        assert!((t.drag_mark(Edge::Out, 2.0) - 5.01).abs() < 1e-9);
        assert!(t.start() < t.end());

        // Out-of-range values clamp to [0, duration]
        assert_eq!(t.drag_mark(Edge::In, -10.0), 0.0);
        assert_eq!(t.drag_mark(Edge::Out, 50.0), 20.0);
        assert_eq!((t.start(), t.end()), (0.0, 20.0));

        // Non-finite values leave marks unchanged
        assert_eq!(t.drag_mark(Edge::In, 4.0), 4.0);
        assert_eq!(t.drag_mark(Edge::Out, 12.0), 12.0);
        assert_eq!(t.drag_mark(Edge::In, f64::NAN), 4.0);
        assert_eq!(t.drag_mark(Edge::Out, f64::NAN), 12.0);
        assert_eq!(t.drag_mark(Edge::In, f64::INFINITY), 4.0);
        assert_eq!(t.drag_mark(Edge::Out, f64::NEG_INFINITY), 12.0);
        assert_eq!((t.start(), t.end()), (4.0, 12.0));
    }

    #[test]
    fn drag_mark_handles_very_short_durations() {
        let mut t = Timeline::default();
        t.set_duration(0.004);

        let in_pos = t.drag_mark(Edge::In, 0.004);
        assert!((in_pos - 0.003).abs() < 1e-9);
        assert!(t.start() < t.end());

        let out_pos = t.drag_mark(Edge::Out, 0.0);
        assert!((out_pos - 0.004).abs() < 1e-9);
        assert!(t.start() < t.end());
    }

    #[test]
    fn ab_loop_bounds_tracks_duration_and_marks() {
        let mut t = Timeline::default();
        assert_eq!(t.ab_loop_bounds(), None);

        t.set_duration(20.0);
        assert_eq!(t.ab_loop_bounds(), Some((0.0, 20.0)));

        assert!(t.mark(Edge::In, 4.5));
        assert!(t.mark(Edge::Out, 12.25));
        assert_eq!(t.ab_loop_bounds(), Some((4.5, 12.25)));

        t.clear_marks();
        assert_eq!(t.ab_loop_bounds(), Some((0.0, 20.0)));
    }

    #[test]
    fn clip_length_and_trim_summary_formatting() {
        assert_eq!(format_clip_length(0.0), "0.0s");
        assert_eq!(format_clip_length(-3.0), "0.0s");
        assert_eq!(format_clip_length(f64::NAN), "0.0s");
        assert_eq!(format_clip_length(32.7), "32.7s");
        assert_eq!(format_clip_length(59.94), "59.9s");
        assert_eq!(format_clip_length(59.96), "1m 0.0s");
        assert_eq!(format_clip_length(132.7), "2m 12.7s");
        assert_eq!(format_clip_length(3599.94), "59m 59.9s");
        assert_eq!(format_clip_length(3599.96), "1h 00m 00s");
        assert_eq!(format_clip_length(3912.0), "1h 05m 12s");

        let mut t = Timeline::default();
        t.set_duration(200.0);
        assert!(t.mark(Edge::In, 12.4));
        assert!(t.mark(Edge::Out, 45.1));
        assert_eq!(format_trim_summary(t), "00:12.400 – 00:45.100  ·  32.7s");

        assert!(t.mark(Edge::Out, 145.1));
        assert_eq!(format_trim_summary(t), "00:12.400 – 02:25.100  ·  2m 12.7s");

        let mut long = Timeline::default();
        long.set_duration(5000.0);
        assert!(long.mark(Edge::Out, 3912.0));
        assert_eq!(
            format_trim_summary(long),
            "00:00.000 – 1:05:12.000  ·  1h 05m 12s"
        );
    }
}
