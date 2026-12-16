//! Window-independent geometry in device-independent pixels. Painting and hit
//! testing share the same layout, including the draggable trim endpoints.
use crate::{
    export::Mode,
    timeline::{Edge, Timeline},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Open,
    Play,
    Back,
    Forward,
    Mute,
    Volume,
    Rate,
    Trim,
    Fullscreen,
    Mark(Edge),
    Handle(Edge),
    Clear,
    Export,
    Mode,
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
    pub track: Rect,
    pub volume: Rect,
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
            height - if view.trim { 164. } else { 88. }
        };
        let row = top + 54.;
        let track = Rect::centered(w / 2., top + 18., (w - 52.).max(1.), 26.);
        let volume = Rect::centered(w - 248., row, 64., 28.);
        let mut buttons = Vec::with_capacity(16);
        if !view.playing_file {
            buttons.push((Open, Rect::centered(w / 2., height / 2. + 34., 174., 44.)));
        } else if !view.hidden {
            for (action, x, size) in [
                (Open, 32., 36.),
                (Back, 82., 36.),
                (Play, 130., 42.),
                (Forward, 178., 36.),
                (Mute, w - 302., 36.),
                (Rate, w - 174., 64.),
                (Trim, w - 96., 80.),
                (Fullscreen, w - 30., 36.),
            ] {
                buttons.push((
                    action,
                    Rect::centered(x, row, size, if action == Play { 42. } else { 34. }),
                ));
            }
            buttons.push((Volume, volume));
            if view.trim {
                for (edge, time, offset) in [
                    (Edge::In, view.time.start(), -5.),
                    (Edge::Out, view.time.end(), 5.),
                ] {
                    let x = track.x + track.w * view.time.fraction(time) as f32;
                    buttons.push((
                        Handle(edge),
                        Rect::centered(x + offset, top + 18., 16., 28.),
                    ));
                }
                let y = top + 115.;
                for (action, x, size) in [
                    (Mark(Edge::In), 89., 138.),
                    (Mark(Edge::Out), 239., 146.),
                    (Clear, 352., 64.),
                    (Mode, w - 209., 112.),
                    (Export, w - 80., 120.),
                ] {
                    buttons.push((action, Rect::centered(x, y, size, 34.)));
                }
            }
            buttons.push((Seek, track));
        }
        Self {
            width,
            height,
            top,
            track,
            volume,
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
    fn trim_and_transport_targets_are_reachable_at_minimum_width() {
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
        assert_eq!(p.track.fraction(-1.), 0.);
        assert_eq!(p.track.fraction(360.), 0.5);
        assert_eq!(p.track.fraction(800.), 1.);
    }

    #[test]
    fn fullscreen_and_welcome_do_not_leave_invisible_buttons() {
        let mut v = View::default();
        let p = Layout::new(&v, 900., 600.);
        assert_eq!(p.hit(450., 334.), Some(Action::Open));
        assert_eq!(p.hit(130., 566.), None);
        v.playing_file = true;
        v.hidden = true;
        let p = Layout::new(&v, 900., 600.);
        assert_eq!(p.hit(130., 566.), Some(Action::Video));
    }
}
