#![windows_subsystem = "windows"]

mod canvas;
mod dialog;
mod paint;
mod popup;
mod settings_panel;
mod window;
use std::{path::PathBuf, ptr::null_mut};
use vane::{
    export::{self, Mode},
    player::{Event, Player, WAKE},
    settings::{BindAction, Settings, key_display},
    timeline::{Edge, RATES, Timeline, step_rate},
    ui::{Action, View},
};
use window::wide;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::ScreenToClient,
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
    settings: Settings,
    requested_speed: f64,
    view: View,
    file: Option<PathBuf>,
    drag: Option<(Action, f32)>,
    export_result: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    close_after_export: bool,
    notice_transient: bool,
    wheel_delta: i32,
    placement: WINDOWPLACEMENT,
    hidden_cursor: POINT,
    click_restarted: bool,
    closing: bool,
}

fn clamp_handle_target(time: Timeline, edge: Edge, target: f64) -> f64 {
    let duration = time.duration();
    match edge {
        Edge::In => target.clamp(0.0, (time.end() - 0.001).max(0.0)),
        Edge::Out => target.clamp((time.start() + 0.001).min(duration), duration),
    }
}

impl App {
    fn export_notice(&self) -> Option<String> {
        if self.close_after_export {
            Some("Closing after export…".into())
        } else if self.view.exporting {
            Some("Exporting…".into())
        } else {
            None
        }
    }

    fn set_transient_notice(&mut self, text: impl Into<String>, ms: u32) {
        self.view.notice = Some(text.into());
        self.notice_transient = true;
        unsafe {
            SetTimer(self.hwnd, 1, ms, None);
        }
    }

    fn set_persistent_notice(&mut self, text: impl Into<String>) {
        self.view.notice = Some(text.into());
        self.notice_transient = false;
        unsafe {
            KillTimer(self.hwnd, 1);
        }
    }

    fn clear_notice(&mut self) {
        self.view.notice = self.export_notice();
        self.notice_transient = false;
        unsafe {
            KillTimer(self.hwnd, 1);
        }
    }

    fn adjust_volume(&mut self, delta: i32) {
        let next = (self.view.volume + delta as f64).clamp(0.0, 100.0);
        self.view.volume = next;
        self.send(&["set", "volume", &next.to_string()]);
        if self.view.muted {
            self.view.muted = false;
            self.send(&["set", "mute", "no"]);
        }
        self.set_transient_notice(format!("Volume {}%", next.round() as i32), 1600);
    }

    fn toggle_mute(&mut self) {
        let muted = !self.view.muted;
        self.view.muted = muted;
        self.send(&["set", "mute", if muted { "yes" } else { "no" }]);
        self.set_transient_notice(if muted { "Muted" } else { "Unmuted" }, 1600);
    }

    fn fullscreen(&mut self) {
        self.view.fullscreen = !self.view.fullscreen;
        self.view.hidden = false;
        self.view.hover = None;
        window::fullscreen(self.hwnd, &mut self.placement, self.view.fullscreen);
        self.show_controls();
    }

    fn show_controls(&mut self) {
        self.view.hidden = false;
        unsafe {
            if self.view.fullscreen {
                SetTimer(self.hwnd, 2, 2000, None);
            } else {
                KillTimer(self.hwnd, 2);
            }
        }
        window::cursor(&self.view);
    }

    fn sync_hover(&mut self) {
        let mut pt = POINT::default();
        unsafe {
            if GetCursorPos(&mut pt) != 0 && ScreenToClient(self.hwnd, &mut pt) != 0 {
                let s = window::scale(self.hwnd);
                let layout = window::layout(self.hwnd, &self.view);
                let (x, y) = (pt.x as f32 / s, pt.y as f32 / s);
                self.view.hover = if x >= 0. && y >= 0. && x < layout.width && y < layout.height {
                    layout.hit(x, y)
                } else {
                    None
                };
            } else {
                self.view.hover = None;
            }
        }
        window::cursor(&self.view);
    }

    fn apply_settings(&mut self, next: Settings) {
        if next.hwdec != self.settings.hwdec {
            self.send(&["set", "hwdec", if next.hwdec { "auto" } else { "no" }]);
        }
        self.view.mode = next.export_mode;
        self.settings = next;
        if let Err(e) = self.settings.save() {
            self.set_transient_notice(format!("Could not save settings. {e}"), 3500);
        }
        window::refresh(self.hwnd, &self.view);
    }

    fn open_settings(&mut self) {
        let anchor = window::layout(self.hwnd, &self.view)
            .buttons
            .iter()
            .find_map(|&(action, rect)| (action == Action::Settings).then_some(rect));
        let hwnd = self.hwnd;
        let current = self.settings.clone();
        settings_panel::show(hwnd, current, anchor, &mut |updated| {
            self.apply_settings(updated.clone());
        });
        if self.view.fullscreen {
            self.show_controls();
        }
        self.sync_hover();
        self.poll();
    }

    fn set_export_mode(&mut self, mode: Mode) {
        let mut next = self.settings.clone();
        next.export_mode = mode;
        self.apply_settings(next);
    }

    fn export_menu(&mut self) {
        let labels = [
            format!(
                "Export clip…   ({})",
                key_display(self.settings.keys.export)
            ),
            "Fast copy   ·   Keyframes".into(),
            "Precise   ·   MP4".into(),
        ];
        let current = if self.view.mode == Mode::Precise {
            2
        } else {
            1
        };
        if let Some(index) = dialog::menu(self.hwnd, &labels, current, None) {
            match index {
                0 => self.export(),
                1 => self.set_export_mode(Mode::Fast),
                2 => self.set_export_mode(Mode::Precise),
                _ => (),
            }
        }
        self.sync_hover();
        self.poll();
    }

    fn trim_menu(&mut self) {
        let keys = self.settings.keys;
        let toggle = if self.view.trim {
            format!("Hide trim handles   ({})", key_display(keys.trim))
        } else {
            format!("Show trim handles   ({})", key_display(keys.trim))
        };
        let labels = [
            format!("Mark In here   ({})", key_display(keys.mark_in)),
            format!("Mark Out here   ({})", key_display(keys.mark_out)),
            "Reset trim".into(),
            toggle,
        ];
        if let Some(index) = dialog::menu(self.hwnd, &labels, usize::MAX, None) {
            match index {
                0 => self.mark(Edge::In, self.view.time.position()),
                1 => self.mark(Edge::Out, self.view.time.position()),
                2 => {
                    self.view.time.clear_marks();
                    self.clear_notice();
                }
                3 => self.view.trim = !self.view.trim,
                _ => (),
            }
        }
        self.sync_hover();
        self.poll();
    }

    fn player_menu(&mut self) {
        let keys = self.settings.keys;
        let labels = [
            "Open video…   (Ctrl+O)".into(),
            if self.view.fullscreen {
                format!("Exit fullscreen   ({})", key_display(keys.fullscreen))
            } else {
                format!("Fullscreen   ({})", key_display(keys.fullscreen))
            },
            if self.view.muted {
                format!("Unmute   ({})", key_display(keys.mute))
            } else {
                format!("Mute   ({})", key_display(keys.mute))
            },
            if self.view.mode == Mode::Fast {
                "Export mode: Fast copy   ·   Switch to Precise"
            } else {
                "Export mode: Precise   ·   Switch to Fast copy"
            }
            .into(),
            "Settings…   (Ctrl+,)".into(),
        ];
        if let Some(index) = dialog::menu(self.hwnd, &labels, usize::MAX, None) {
            match index {
                0 => self.choose_file(),
                1 => self.fullscreen(),
                2 => self.toggle_mute(),
                3 => {
                    let next = if self.view.mode == Mode::Fast {
                        Mode::Precise
                    } else {
                        Mode::Fast
                    };
                    self.set_export_mode(next);
                }
                4 => self.open_settings(),
                _ => (),
            }
        }
        self.sync_hover();
        self.poll();
    }

    fn context_menu(&mut self, x: f32, y: f32) {
        let layout = window::layout(self.hwnd, &self.view);
        match layout.hit(x, y) {
            Some(Action::Export) => self.export_menu(),
            Some(Action::Trim | Action::Handle(_)) => self.trim_menu(),
            Some(Action::Rate) => self.speed_menu(),
            _ => self.player_menu(),
        }
    }

    fn export(&mut self) {
        if self.view.exporting {
            return;
        }
        let Some(input) = self.file.clone() else {
            return;
        };
        let mode = self.view.mode;
        let time = self.view.time;
        if time.duration() <= 0. {
            return;
        }
        let ext = mode.extension(&input);
        let initial_dir = self
            .settings
            .export_dir
            .as_deref()
            .filter(|p| p.is_dir())
            .or_else(|| input.parent());
        let name = export::suggested_name(&input, mode, initial_dir);
        let result = dialog::choose(self.hwnd, Some((&name, &ext)), initial_dir);
        self.poll();
        let dest = match result {
            Ok(Some(dest)) => dest,
            Ok(None) => return,
            Err(e) => {
                self.set_transient_notice(e, 3500);
                return;
            }
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let hwnd = self.hwnd as usize;
        self.view.exporting = true;
        self.set_persistent_notice("Exporting…");
        self.export_result = Some(rx);
        std::thread::spawn(move || {
            let result = export::run(&input, time, mode, &dest);
            let _ = tx.send(result);
            unsafe {
                PostMessageW(hwnd as HWND, WAKE, 0, 0);
            }
        });
    }

    fn check_export(&mut self) {
        let Some(rx) = &self.export_result else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Export worker stopped.".into()),
        };
        self.export_result = None;
        self.view.exporting = false;
        match result {
            Ok(()) => self.set_transient_notice("Clip saved", 3500),
            Err(e) => {
                self.clear_notice();
                unsafe {
                    MessageBoxW(
                        self.hwnd,
                        wide(&e).as_ptr(),
                        w!("Could not export clip"),
                        MB_ICONERROR,
                    );
                }
                self.poll();
            }
        }
        if self.close_after_export {
            self.close();
        }
    }

    fn close(&mut self) {
        if self.view.exporting {
            self.close_after_export = true;
            self.send(&["set", "pause", "yes"]);
            self.set_persistent_notice("Closing after export…");
            return;
        }
        self.closing = true;
        if self.player.is_some() {
            self.send(&["quit"]);
        } else {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }

    fn mark(&mut self, edge: Edge, seconds: f64) {
        self.view.trim = true;
        if self.view.time.mark(edge, seconds) {
            if self.notice_transient || !self.view.exporting {
                self.clear_notice();
            }
        } else {
            self.set_transient_notice(
                match edge {
                    Edge::In => "Set In before Out",
                    Edge::Out => "Set Out after In",
                },
                2000,
            );
        }
    }

    fn drag_to(&mut self, x: f32, y: f32, finish: bool) {
        let Some((action, offset)) = self.drag else {
            return;
        };
        let layout = window::layout(self.hwnd, &self.view);
        let mut target = layout.track.fraction(x - offset) * self.view.time.duration();
        if let Action::Handle(edge) = action {
            target = clamp_handle_target(self.view.time, edge, target);
            self.mark(edge, target);
        }
        self.view.time.set_position(target);
        if finish {
            self.send(&["seek", &target.to_string(), "absolute+exact"]);
            self.drag = None;
            unsafe {
                ReleaseCapture();
            }
            self.view.hover = window::layout(self.hwnd, &self.view).hit(x, y);
            window::cursor(&self.view);
        }
    }

    fn choose_file(&mut self) {
        let initial_dir = self.file.as_deref().and_then(std::path::Path::parent);
        let result = dialog::choose(self.hwnd, None, initial_dir);
        // Native dialogs run a nested message pump which can consume WAKE.
        self.poll();
        let err = match result {
            Ok(Some(path)) => self.open(path).err(),
            Err(e) => Some(e),
            Ok(None) => None,
        };
        if let Some(e) = err {
            if self.view.playing_file {
                self.set_transient_notice(e, 3500);
            } else {
                self.set_persistent_notice(e);
            }
        }
    }

    fn speed(&mut self, rate: f64) {
        // Key repeats can arrive before the preceding speed notification.
        // Step from the last request and display only the confirmed rate.
        self.requested_speed = rate;
        self.send(&["set", "speed", &rate.to_string()]);
    }

    fn speed_menu(&mut self) {
        let labels = RATES.map(|s| format!("{s}×"));
        let selected = RATES
            .iter()
            .position(|&s| (s - self.view.speed).abs() < 0.01)
            .unwrap_or(usize::MAX);
        let anchor = window::layout(self.hwnd, &self.view)
            .buttons
            .iter()
            .find_map(|&(action, rect)| (action == Action::Rate).then_some(rect));
        if let Some(index) = dialog::menu(self.hwnd, &labels, selected, anchor) {
            self.speed(RATES[index]);
        }
        if self.view.fullscreen {
            self.show_controls();
        }
        self.sync_hover();
        self.poll();
    }

    fn click(&mut self, x: f32, y: f32) {
        self.click_restarted = false;
        let layout = window::layout(self.hwnd, &self.view);
        match layout.hit(x, y) {
            Some(Action::Open) => self.choose_file(),
            Some(Action::Video) => {
                self.click_restarted = self.view.ended;
                self.toggle();
            }
            Some(Action::Play) => self.toggle(),
            Some(Action::Rate) => self.speed_menu(),
            Some(Action::Export) => self.export(),
            Some(Action::Settings) => self.open_settings(),
            Some(Action::Trim) => self.view.trim = !self.view.trim,
            Some(action @ (Action::Seek | Action::Handle(_))) => {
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
                self.view.hover = Some(action);
                self.drag = Some((action, offset));
                self.drag_to(x, y, false);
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
            self.player = Some(unsafe { Player::new(self.hwnd, self.video, self.settings.hwdec)? });
        }
        let player = self.player.as_ref().unwrap();
        player.send(&["loadfile", &path.to_string_lossy(), "replace"])?;
        player.send(&["set", "pause", "no"])?;
        self.view.time = Timeline::default();
        self.view.playing_file = true;
        self.view.ended = false;
        self.view.trim = false;
        self.click_restarted = false;
        self.show_controls();
        self.set_persistent_notice("Opening…");
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        unsafe {
            SetWindowTextW(self.hwnd, wide(&format!("{name}  —  Vane")).as_ptr());
        }
        self.file = Some(path);
        Ok(())
    }

    fn send(&mut self, args: &[&str]) {
        if let Some(player) = &self.player {
            if let Err(e) = player.send(args) {
                self.set_transient_notice(e, 3500);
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
        if !repeat && key == VK_OEM_COMMA && ctrl {
            self.open_settings();
            return;
        }
        if !repeat && ((key == VK_O && ctrl) || (!self.view.playing_file && key == VK_RETURN)) {
            self.choose_file();
            return;
        }
        if !self.view.playing_file {
            return;
        }
        if !ctrl {
            if let Some(action) = self.settings.keys.action_for(key) {
                match action {
                    BindAction::Play if !repeat => self.toggle(),
                    BindAction::Rewind => {
                        let step = (-self.settings.seek_step).to_string();
                        self.send(&["seek", &step, "relative+exact"]);
                    }
                    BindAction::Forward => {
                        let step = self.settings.seek_step.to_string();
                        self.send(&["seek", &step, "relative+exact"]);
                    }
                    BindAction::QuickSpeed if !repeat => {
                        let rate = self.settings.toggle_quick_speed(self.requested_speed);
                        self.speed(rate);
                    }
                    BindAction::SpeedDown => {
                        let rate = self.settings.adjust_speed(self.requested_speed, false);
                        self.speed(rate);
                    }
                    BindAction::SpeedUp => {
                        let rate = self.settings.adjust_speed(self.requested_speed, true);
                        self.speed(rate);
                    }
                    BindAction::Trim if !repeat => self.view.trim = !self.view.trim,
                    BindAction::MarkIn if !repeat => self.mark(Edge::In, self.view.time.position()),
                    BindAction::MarkOut if !repeat => {
                        self.mark(Edge::Out, self.view.time.position())
                    }
                    BindAction::Export if !repeat => self.export(),
                    BindAction::Mute if !repeat => self.toggle_mute(),
                    BindAction::Fullscreen if !repeat => self.fullscreen(),
                    _ => (),
                }
                return;
            }
        }
        match key {
            VK_UP | VK_DOWN => {
                let delta = if key == VK_UP {
                    self.settings.volume_step
                } else {
                    -self.settings.volume_step
                };
                self.adjust_volume(delta);
            }
            VK_F11 if !repeat => self.fullscreen(),
            VK_ESCAPE if self.view.fullscreen => self.fullscreen(),
            VK_ESCAPE => self.view.trim = false,
            VK_HOME => self.send(&["seek", "0", "absolute+exact"]),
            VK_OEM_PERIOD => self.send(&["frame-step"]),
            VK_OEM_COMMA if !ctrl => self.send(&["frame-back-step"]),
            VK_0 | VK_NUMPAD0 => self.speed(1.),
            VK_OEM_PLUS | VK_ADD | VK_OEM_MINUS | VK_SUBTRACT => {
                let rate = step_rate(self.requested_speed, matches!(key, VK_OEM_PLUS | VK_ADD));
                self.speed(rate);
            }
            _ => (),
        }
    }

    fn poll(&mut self) {
        self.check_export();
        while let Some(ev) = self.player.as_mut().and_then(Player::poll) {
            match ev {
                Event::Loaded => self.clear_notice(),
                Event::Shutdown => {
                    self.player = None;
                    unsafe {
                        DestroyWindow(self.hwnd);
                    }
                    return;
                }
                Event::Failure(e) => {
                    self.view.playing_file = false;
                    if self.view.fullscreen {
                        self.fullscreen();
                    }
                    self.set_persistent_notice(format!("Cannot play this file. {e}"));
                    self.file = None;
                    unsafe {
                        SetWindowTextW(self.hwnd, w!("Vane"));
                    }
                }
                Event::CommandError(e) => self.set_transient_notice(e, 3500),
                Event::Position(t) => {
                    if !matches!(self.drag, Some((Action::Seek | Action::Handle(_), _))) {
                        self.view.time.set_position(t);
                    }
                }
                Event::Duration(d) => self.view.time.set_duration(d),
                Event::Speed(s) => self.view.speed = s,
                Event::Paused(p) => self.view.paused = p,
                Event::Ended(b) => self.view.ended = b,
                Event::Volume(n) => self.view.volume = n,
                Event::Muted(b) => self.view.muted = b,
            }
        }
    }

    fn message(&mut self, msg: &MSG) -> bool {
        match msg.message {
            WAKE => self.poll(),
            window::CLOSE if !self.closing => self.close(),
            WM_TIMER if msg.wParam == 1 => {
                unsafe {
                    KillTimer(self.hwnd, 1);
                }
                if self.notice_transient {
                    self.notice_transient = false;
                    self.view.notice = self.export_notice();
                }
            }
            WM_TIMER if msg.wParam == 2 => {
                unsafe {
                    KillTimer(self.hwnd, 2);
                }
                if self.view.fullscreen
                    && !self.view.trim
                    && self.drag.is_none()
                    && matches!(self.view.hover, None | Some(Action::Video))
                {
                    self.view.hidden = true;
                    unsafe {
                        GetCursorPos(&mut self.hidden_cursor);
                    }
                    window::cursor(&self.view);
                }
            }
            WM_KEYDOWN if !self.closing => {
                if self.view.fullscreen {
                    self.show_controls();
                }
                self.key(msg.wParam as u16, msg.lParam & (1 << 30) != 0)
            }
            WM_LBUTTONDBLCLK if !self.closing && self.view.playing_file => {
                if self.view.hover == Some(Action::Video) {
                    if !std::mem::take(&mut self.click_restarted) {
                        self.toggle();
                    }
                    self.fullscreen();
                }
            }
            WM_RBUTTONUP if !self.closing && self.view.playing_file => {
                if self.view.fullscreen {
                    self.show_controls();
                }
                let scale = window::scale(self.hwnd);
                let x = msg.lParam as i16 as f32 / scale;
                let y = (msg.lParam >> 16) as i16 as f32 / scale;
                self.context_menu(x, y);
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE if !self.closing => {
                // Expanding the child also posts WM_MOUSEMOVE for a stationary cursor.
                if msg.message == WM_MOUSEMOVE
                    && self.view.hidden
                    && self.hidden_cursor.x == msg.pt.x
                    && self.hidden_cursor.y == msg.pt.y
                {
                    return true;
                }
                let was_hidden = self.view.hidden;
                if self.view.fullscreen {
                    self.show_controls();
                }
                let scale = window::scale(self.hwnd);
                let x = msg.lParam as i16 as f32 / scale;
                let y = (msg.lParam >> 16) as i16 as f32 / scale;
                if msg.message == WM_LBUTTONDOWN {
                    self.click(x, y);
                } else if self.drag.is_some() {
                    self.drag_to(x, y, msg.message == WM_LBUTTONUP || msg.wParam & 1 == 0);
                } else {
                    let hit = window::layout(self.hwnd, &self.view).hit(x, y);
                    if !was_hidden && hit == self.view.hover {
                        return true;
                    }
                    self.view.hover = hit;
                    window::cursor(&self.view);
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
            WM_MOUSEWHEEL if !self.closing && self.view.playing_file => {
                self.wheel_delta += (msg.wParam >> 16) as i16 as i32;
                let steps = self.wheel_delta / WHEEL_DELTA as i32;
                if steps != 0 {
                    self.wheel_delta %= WHEEL_DELTA as i32;
                    if self.view.fullscreen {
                        self.show_controls();
                    }
                    self.adjust_volume(steps * self.settings.volume_step);
                }
            }
            WM_MOUSELEAVE => self.view.hover = None,
            WM_DROPFILES if !self.closing => unsafe {
                let drop = msg.wParam as HDROP;
                let mut name = vec![0u16; DragQueryFileW(drop, 0, null_mut(), 0) as usize + 1];
                let n = DragQueryFileW(drop, 0, name.as_mut_ptr(), name.len() as u32);
                DragFinish(drop);
                if let Err(e) = self.open(String::from_utf16_lossy(&name[..n as usize]).into()) {
                    if self.view.playing_file {
                        self.set_transient_notice(e, 3500);
                    } else {
                        self.set_persistent_notice(e);
                    }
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
                self.set_persistent_notice(e);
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
    let settings = Settings::load();
    let view = View {
        mode: settings.export_mode,
        ..Default::default()
    };
    match window::create() {
        Ok((hwnd, video)) => App {
            hwnd,
            video,
            player: None,
            settings,
            requested_speed: 1.0,
            view,
            file: None,
            drag: None,
            export_result: None,
            close_after_export: false,
            notice_transient: false,
            wheel_delta: 0,
            placement: WINDOWPLACEMENT::default(),
            hidden_cursor: POINT::default(),
            click_restarted: false,
            closing: false,
        }
        .run(),
        Err(e) => unsafe {
            MessageBoxW(null_mut(), wide(&e).as_ptr(), w!("Vane"), MB_ICONERROR);
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_in_handle_never_overshoots_out() {
        let mut time = Timeline::default();
        time.set_duration(20.0);
        assert!(time.mark(Edge::Out, 12.0));

        let clamped = clamp_handle_target(time, Edge::In, 15.0);
        assert!((clamped - 11.999).abs() < 1e-9);
        assert!(clamped < time.end());
        assert!(time.mark(Edge::In, clamped));
        assert_eq!(time.start(), clamped);
    }

    #[test]
    fn clamp_out_handle_never_overshoots_in() {
        let mut time = Timeline::default();
        time.set_duration(20.0);
        assert!(time.mark(Edge::In, 8.0));

        let clamped = clamp_handle_target(time, Edge::Out, 3.0);
        assert!((clamped - 8.001).abs() < 1e-9);
        assert!(clamped > time.start());
        assert!(time.mark(Edge::Out, clamped));
        assert_eq!(time.end(), clamped);
    }

    #[test]
    fn clamp_handle_passes_through_in_bounds_targets() {
        let mut time = Timeline::default();
        time.set_duration(20.0);
        assert!(time.mark(Edge::In, 4.0));
        assert!(time.mark(Edge::Out, 16.0));

        assert_eq!(clamp_handle_target(time, Edge::In, 10.0), 10.0);
        assert_eq!(clamp_handle_target(time, Edge::Out, 12.5), 12.5);
        assert_eq!(clamp_handle_target(time, Edge::In, -5.0), 0.0);
        assert_eq!(clamp_handle_target(time, Edge::Out, 25.0), 20.0);
    }

    #[test]
    fn clamp_handle_handles_zero_and_tiny_durations() {
        let zero = Timeline::default();
        assert_eq!(clamp_handle_target(zero, Edge::In, 1.0), 0.0);
        assert_eq!(clamp_handle_target(zero, Edge::Out, 1.0), 0.0);

        let mut tiny_end = Timeline::default();
        tiny_end.set_duration(10.0);
        assert!(tiny_end.mark(Edge::Out, 0.0005));
        let clamped_in = clamp_handle_target(tiny_end, Edge::In, 5.0);
        assert_eq!(clamped_in, 0.0);
        assert!(tiny_end.mark(Edge::In, clamped_in));

        let mut near_end = Timeline::default();
        near_end.set_duration(10.0);
        assert!(near_end.mark(Edge::In, 9.9995));
        let clamped_out = clamp_handle_target(near_end, Edge::Out, 1.0);
        assert_eq!(clamped_out, 10.0);
        assert!(near_end.mark(Edge::Out, clamped_out));
    }
}
