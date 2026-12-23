//! Window-independent geometry in device-independent pixels. Painting and hit
//! testing share the same layout, including the draggable trim endpoints.
use crate::{
    export::Mode,
    timeline::{Edge, Timeline},
};

pub const BAR_HEIGHT: f32 = 76.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Open,
    Play,
    Rate,
    Trim,
    Handle(Edge),
    Export,
    Settings,
    Seek,
    Video,
}

#[derive(Clone, PartialEq)]
pub struct View {
    pub playing_file: bool,
    pub paused: bool,
    pub ended: bool,
    pub time: Timeline,
    pub speed: f64,
    pub volume: f64,
    pub muted: bool,
    pub trim: bool,
    pub mode: Mode,
    pub exporting: bool,
    pub export_progress: Option<u8>,
    pub fullscreen: bool,
    pub hidden: bool,
    pub hover: Option<Action>,
    pub notice: Option<String>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            playing_file: false,
            paused: false,
            ended: false,
            time: Timeline::default(),
            speed: 1.0,
            volume: 100.0,
            muted: false,
            trim: false,
            mode: Mode::Fast,
            exporting: false,
            export_progress: None,
            fullscreen: false,
            hidden: false,
            hover: None,
            notice: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn centered(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            x: x - w / 2.,
            y: y - h / 2.,
            w,
            h,
        }
    }
    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn fraction(self, x: f32) -> f64 {
        ((x - self.x) / self.w).clamp(0., 1.) as f64
    }
}

pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub row: f32,
    pub clock: Rect,
    pub track: Rect,
    pub buttons: Vec<(Action, Rect)>,
}

impl Layout {
    pub fn new(view: &View, width: f32, height: f32) -> Self {
        use Action::*;
        let w = width;
        let top = if view.hidden {
            height
        } else if !view.playing_file {
            0.
        } else {
            (height - BAR_HEIGHT).max(0.)
        };
        let row = top + BAR_HEIGHT / 2.;
        let long_clock = view.time.duration() >= 3600.;
        let (clock_x, clock_w, track_left) = if long_clock {
            (138., 140., 226.)
        } else {
            (122., 108., 194.)
        };
        let track_right = (w - 230.).max(track_left + 1.);
        let clock = Rect::centered(clock_x, row, clock_w, 28.);
        let track = Rect::centered(
            (track_left + track_right) / 2.,
            row,
            track_right - track_left,
            30.,
        );
        let mut buttons = Vec::with_capacity(9);
        if !view.playing_file {
            buttons.push((Open, Rect::centered(w / 2., height / 2. + 46., 176., 44.)));
            buttons.push((Settings, Rect::centered(w - 38., height - 38., 38., 38.)));
        } else if !view.hidden {
            for (action, x, size) in [
                (Play, 41., 38.),
                (Rate, w - 180., 54.),
                (Trim, w - 128., 38.),
                (Export, w - 82., 38.),
                (Settings, w - 36., 38.),
            ] {
                buttons.push((action, Rect::centered(x, row, size, 38.)));
            }
            if view.trim {
                for (edge, time, offset) in [
                    (Edge::In, view.time.start(), -4.),
                    (Edge::Out, view.time.end(), 4.),
                ] {
                    let x = track.x + track.w * view.time.fraction(time) as f32;
                    buttons.push((Handle(edge), Rect::centered(x + offset, row, 18., 34.)));
                }
            }
            buttons.push((Seek, track));
        }
        Self {
            width,
            height,
            top,
            row,
            clock,
            track,
            buttons,
        }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        if y < self.top {
            return Some(Action::Video);
        }
        self.buttons
            .iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(a, _)| *a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_trim_and_transport_targets_are_reachable_at_minimum_width() {
        let mut v = View {
            playing_file: true,
            trim: true,
            ..Default::default()
        };
        v.time.set_duration(10.);
        let p = Layout::new(&v, 720., 400.);
        for &(a, r) in &p.buttons {
            let (x, y) = r.center();
            assert_eq!(p.hit(x, y), Some(a));
        }
        assert_eq!(p.track.fraction(p.track.x - 10.), 0.);
        assert!((p.track.fraction(p.track.center().0) - 0.5).abs() < 1e-6);
        assert_eq!(p.track.fraction(p.track.x + p.track.w + 10.), 1.);
    }

    #[test]
    fn trim_toggle_preserves_video_viewport_height() {
        let mut v = View {
            playing_file: true,
            ..Default::default()
        };
        let plain = Layout::new(&v, 1280., 720.);
        v.trim = true;
        let trimmed = Layout::new(&v, 1280., 720.);
        assert_eq!(plain.top, trimmed.top);
        assert_eq!(plain.row, trimmed.row);
        assert_eq!(plain.track.x, trimmed.track.x);
        assert_eq!(plain.track.w, trimmed.track.w);
    }

    #[test]
    fn fullscreen_and_welcome_do_not_leave_invisible_buttons() {
        let mut v = View::default();
        let p = Layout::new(&v, 900., 600.);
        assert_eq!(p.hit(450., 346.), Some(Action::Open));
        assert_eq!(p.hit(41., 562.), None);
        v.playing_file = true;
        v.hidden = true;
        let p = Layout::new(&v, 900., 600.);
        assert_eq!(p.hit(41., 562.), Some(Action::Video));
    }

    #[test]
    fn long_duration_clock_does_not_overlap_play_or_track_at_minimum_width() {
        let mut v = View {
            playing_file: true,
            trim: true,
            ..Default::default()
        };
        v.time.set_duration(7200.);
        for width in [720., 740.] {
            let p = Layout::new(&v, width, 400.);
            let play = p
                .buttons
                .iter()
                .find(|&&(a, _)| a == Action::Play)
                .unwrap()
                .1;
            let in_handle = p
                .buttons
                .iter()
                .find(|&&(a, _)| a == Action::Handle(Edge::In))
                .unwrap()
                .1;
            assert!(play.x + play.w < p.clock.x);
            assert!(p.clock.x + p.clock.w < p.track.x);
            assert!(p.clock.x + p.clock.w < in_handle.x);
            assert!(p.track.w >= 200.);
            for &(a, r) in &p.buttons {
                let (x, y) = r.center();
                assert_eq!(p.hit(x, y), Some(a));
            }
        }
    }
}
