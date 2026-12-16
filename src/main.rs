#![windows_subsystem = "windows"]

mod canvas;
mod dialog;
mod paint;
mod window;
use kite::{
    player::{Event, Player, WAKE},
    timeline::{Edge, RATES, Timeline, step_rate},
    ui::{Action, View},
};
use std::{path::PathBuf, ptr::null_mut};
use window::wide;
use windows_sys::{
    Win32::{
        Foundation::*,
        UI::{
            Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*,
        },
    },
    core::w,
};

struct App {
    hwnd: HWND,
    video: HWND,
    player: Option<Player>,
    view: View,
    file: Option<PathBuf>,
    drag: Option<(Action, f32)>,
    closing: bool,
}

impl App {
    fn mark(&mut self, edge: Edge, seconds: f64) {
        self.view.trim = true;
        self.view.notice = if self.view.time.mark(edge, seconds) {
            None
        } else {
            Some(
                match edge {
                    Edge::In => "Set In before Out",
                    Edge::Out => "Set Out after In",
                }
                .into(),
            )
        };
    }

    fn drag_to(&mut self, x: f32, finish: bool) {
        let Some((action, offset)) = self.drag else {
            return;
        };
        let layout = window::layout(self.hwnd, &self.view);
        if action == Action::Volume {
            self.volume(layout.volume.fraction(x) * 100.);
        } else {
            let target = layout.track.fraction(x - offset) * self.view.time.duration();
            if let Action::Handle(edge) = action {
                self.mark(edge, target);
            }
            self.view.time.set_position(target);
            if finish {
                self.send(&["seek", &target.to_string(), "absolute+exact"]);
            }
        }
        if finish {
            self.drag = None;
            unsafe {
                ReleaseCapture();
            }
        }
    }

    fn choose_file(&mut self) {
        let result = dialog::choose(self.hwnd, None);
        // Native dialogs run a nested message pump which can consume WAKE.
        self.poll();
        match result {
            Ok(Some(path)) => {
                if let Err(e) = self.open(path) {
                    self.view.notice = Some(e);
                }
            }
            Err(e) => self.view.notice = Some(e),
            _ => (),
        }
    }

    fn speed_menu(&mut self) {
        let labels = RATES.map(|s| format!("{s}×"));
        let selected = RATES
            .iter()
            .position(|&s| (s - self.view.speed).abs() < 0.01)
            .unwrap_or(3);
        if let Some(index) = dialog::menu(self.hwnd, &labels, selected) {
            self.send(&["set", "speed", &RATES[index].to_string()]);
        }
        self.poll();
    }

    fn volume(&mut self, value: f64) {
        self.send(&["set", "volume", &value.clamp(0., 100.).round().to_string()]);
        if self.view.muted {
            self.send(&["set", "mute", "no"]);
        }
    }

    fn click(&mut self, x: f32, y: f32) {
        let layout = window::layout(self.hwnd, &self.view);
        match layout.hit(x, y) {
            Some(Action::Open) => self.choose_file(),
            Some(Action::Video | Action::Play) => self.toggle(),
            Some(Action::Back) => self.key(VK_LEFT, false),
            Some(Action::Forward) => self.key(VK_RIGHT, false),
            Some(Action::Rate) => self.speed_menu(),
            Some(Action::Mute) => self.key(VK_M, false),
            Some(Action::Trim) => self.view.trim = !self.view.trim,
            Some(Action::Mark(edge)) => self.mark(edge, self.view.time.position()),
            Some(Action::Clear) => {
                self.view.time.clear_marks();
                self.view.notice = None;
            }
            Some(action @ (Action::Seek | Action::Volume | Action::Handle(_))) => {
                let offset = if let Action::Handle(edge) = action {
                    let t = self.view.time;
                    let old = if edge == Edge::In { t.start() } else { t.end() };
                    x - (layout.track.x + layout.track.w * t.fraction(old) as f32)
                } else {
                    0.
                };
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.drag = Some((action, offset));
                self.drag_to(x, false);
            }
            _ => (),
        }
    }

    fn open(&mut self, path: PathBuf) -> Result<(), String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        if !path.is_file() {
            return Err("Choose a local video file.".into());
        }
        if self.player.is_none() {
            self.player = Some(unsafe { Player::new(self.hwnd, self.video)? });
        }
        let player = self.player.as_ref().unwrap();
        player.send(&["loadfile", &path.to_string_lossy(), "replace"])?;
        player.send(&["set", "pause", "no"])?;
        self.view.time = Timeline::default();
        self.view.playing_file = true;
        self.view.ended = false;
        self.view.trim = false;
        self.view.notice = Some("Opening…".into());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        unsafe {
            SetWindowTextW(self.hwnd, wide(&format!("{name}  —  Kite")).as_ptr());
        }
        self.file = Some(path);
        Ok(())
    }

    fn send(&mut self, args: &[&str]) {
        if let Some(player) = &self.player {
            if let Err(e) = player.send(args) {
                self.view.notice = Some(e);
            }
        }
    }

    fn toggle(&mut self) {
        if self.view.ended {
            self.send(&["seek", "0", "absolute+exact"]);
            self.send(&["set", "pause", "no"]);
        } else {
            self.send(&["cycle", "pause"]);
        }
    }

    fn key(&mut self, key: u16, repeat: bool) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) < 0 };
        if !repeat && ((key == VK_O && ctrl) || (!self.view.playing_file && key == VK_RETURN)) {
            self.choose_file();
            return;
        }
        if !self.view.playing_file {
            return;
        }
        match key {
            VK_SPACE if !repeat => self.toggle(),
            VK_LEFT => self.send(&["seek", "-5", "relative+exact"]),
            VK_RIGHT => self.send(&["seek", "5", "relative+exact"]),
            VK_UP => self.volume(self.view.volume + 5.),
            VK_DOWN => self.volume(self.view.volume - 5.),
            VK_M if !repeat => self.send(&["cycle", "mute"]),
            VK_T if !repeat => self.view.trim = !self.view.trim,
            VK_I if !repeat => self.mark(Edge::In, self.view.time.position()),
            VK_O if !repeat && !ctrl => self.mark(Edge::Out, self.view.time.position()),
            VK_ESCAPE => self.view.trim = false,
            VK_HOME => self.send(&["seek", "0", "absolute+exact"]),
            VK_OEM_PERIOD => self.send(&["frame-step"]),
            VK_OEM_COMMA => self.send(&["frame-back-step"]),
            VK_0 | VK_NUMPAD0 => self.send(&["set", "speed", "1"]),
            VK_OEM_PLUS | VK_ADD | VK_OEM_MINUS | VK_SUBTRACT => {
                let rate = step_rate(self.view.speed, matches!(key, VK_OEM_PLUS | VK_ADD));
                self.send(&["set", "speed", &rate.to_string()]);
            }
            _ => (),
        }
    }

    fn poll(&mut self) {
        while let Some(ev) = self.player.as_mut().and_then(Player::poll) {
            let v = &mut self.view;
            match ev {
                Event::Loaded => v.notice = None,
                Event::Shutdown => {
                    self.player = None;
                    unsafe {
                        DestroyWindow(self.hwnd);
                    }
                    return;
                }
                Event::Failure(e) => {
                    v.playing_file = false;
                    v.notice = Some(format!("Cannot play this file. {e}"));
                    self.file = None;
                    unsafe {
                        SetWindowTextW(self.hwnd, w!("Kite"));
                    }
                }
                Event::CommandError(e) => v.notice = Some(e),
                Event::Position(t) => {
                    if !matches!(self.drag, Some((Action::Seek | Action::Handle(_), _))) {
                        v.time.set_position(t);
                    }
                }
                Event::Duration(d) => v.time.set_duration(d),
                Event::Speed(s) => v.speed = s,
                Event::Paused(p) => v.paused = p,
                Event::Ended(b) => v.ended = b,
                Event::Volume(n) => v.volume = n,
                Event::Muted(b) => v.muted = b,
            }
        }
    }

    fn message(&mut self, msg: &MSG) -> bool {
        match msg.message {
            WAKE => self.poll(),
            window::CLOSE if !self.closing => {
                self.closing = true;
                if self.player.is_some() {
                    self.send(&["quit"]);
                } else {
                    unsafe {
                        DestroyWindow(self.hwnd);
                    }
                }
            }
            WM_KEYDOWN if !self.closing => self.key(msg.wParam as u16, msg.lParam & (1 << 30) != 0),
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE if !self.closing => {
                let scale = window::scale(self.hwnd);
                let x = msg.lParam as i16 as f32 / scale;
                let y = (msg.lParam >> 16) as i16 as f32 / scale;
                if msg.message == WM_LBUTTONDOWN {
                    self.click(x, y);
                } else if self.drag.is_some() {
                    self.drag_to(x, msg.message == WM_LBUTTONUP || msg.wParam & 1 == 0);
                } else {
                    let hit = window::layout(self.hwnd, &self.view).hit(x, y);
                    if hit == self.view.hover {
                        return true;
                    }
                    self.view.hover = hit;
                    unsafe {
                        TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: self.hwnd,
                            dwHoverTime: 0,
                        });
                    }
                }
            }
            WM_MOUSELEAVE => self.view.hover = None,
            WM_DROPFILES if !self.closing => unsafe {
                let drop = msg.wParam as HDROP;
                let mut name = vec![0u16; DragQueryFileW(drop, 0, null_mut(), 0) as usize + 1];
                let n = DragQueryFileW(drop, 0, name.as_mut_ptr(), name.len() as u32);
                DragFinish(drop);
                if let Err(e) = self.open(String::from_utf16_lossy(&name[..n as usize]).into()) {
                    self.view.notice = Some(e);
                }
            },
            _ => return false,
        }
        if !self.closing {
            window::refresh(self.hwnd, &self.view);
        }
        true
    }

    fn run(mut self) {
        if let Some(path) = std::env::args_os().nth(1) {
            if let Err(e) = self.open(path.into()) {
                self.view.notice = Some(e);
            }
            window::refresh(self.hwnd, &self.view);
        }
        unsafe {
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.hwnd != self.hwnd || !self.message(&msg) {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

fn main() {
    let _graphics = canvas::Graphics::start().expect("Windows GDI+ initialization failed");
    match window::create() {
        Ok((hwnd, video)) => App {
            hwnd,
            video,
            player: None,
            view: View::default(),
            file: None,
            drag: None,
            closing: false,
        }
        .run(),
        Err(e) => unsafe {
            MessageBoxW(null_mut(), wide(&e).as_ptr(), w!("Kite"), MB_ICONERROR);
        },
    }
}
