#![windows_subsystem = "windows"]

mod canvas;
mod dialog;
mod paint;
mod settings_panel;
mod window;
use std::{
    path::PathBuf,
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use vane::{
    export::{self, Mode, Outcome},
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

struct DragState {
    action: Action,
    offset: f32,
    was_playing: bool,
    last_seek: Option<Instant>,
}

enum ExportEvent {
    Progress(u8),
    Done(Result<Outcome, String>),
}

struct App {
    hwnd: HWND,
    video: HWND,
    player: Option<Player>,
    settings: Settings,
    requested_speed: f64,
    trim_loop: bool,
    view: View,
    file: Option<PathBuf>,
    drag: Option<DragState>,
    export_rx: Option<std::sync::mpsc::Receiver<ExportEvent>>,
    export_cancel: Option<Arc<AtomicBool>>,
    close_after_export: bool,
    placement: WINDOWPLACEMENT,
    hidden_cursor: POINT,
    closing: bool,
}

impl App {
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
            self.view.notice = Some(format!("Could not save settings. {e}"));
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
        let first = if self.view.exporting {
            "Cancel export".into()
        } else {
            format!(
                "Export clip…   ({})",
                key_display(self.settings.keys.export)
            )
        };
        let labels = [
            first,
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
                0 => {
                    if self.view.exporting {
                        self.cancel_export();
                    } else {
                        self.export();
                    }
                }
                1 => self.set_export_mode(Mode::Fast),
                2 => self.set_export_mode(Mode::Precise),
                _ => (),
            }
        }
        self.sync_hover();
        self.poll();
    }

    fn sync_trim_loop(&mut self) {
        if self.trim_loop && self.view.trim {
            if let Some((a, b)) = self.view.time.ab_loop_bounds() {
                let a = format!("{a:.6}");
                let b = format!("{b:.6}");
                self.send(&["set", "ab-loop-a", &a]);
                self.send(&["set", "ab-loop-b", &b]);
                return;
            }
        }
        self.clear_trim_loop();
    }

    fn clear_trim_loop(&mut self) {
        if self.trim_loop {
            self.trim_loop = false;
            if self.player.is_some() {
                self.send(&["set", "ab-loop-a", "no"]);
                self.send(&["set", "ab-loop-b", "no"]);
            }
        }
    }

    fn set_trim(&mut self, enabled: bool) {
        self.view.trim = enabled;
        if !enabled {
            self.clear_trim_loop();
        }
    }

    fn reset_trim(&mut self) {
        self.view.time.clear_marks();
        self.clear_trim_loop();
        if !self.view.exporting {
            self.view.notice = None;
        }
    }

    fn jump_to(&mut self, edge: Edge) {
        if self.view.time.duration() <= 0.0 {
            return;
        }
        let target = match edge {
            Edge::In => self.view.time.start(),
            Edge::Out => self.view.time.end(),
        };
        self.view.time.set_position(target);
        self.send(&["seek", &target.to_string(), "absolute+exact"]);
    }

    fn toggle_trim_loop(&mut self) {
        if self.trim_loop {
            self.clear_trim_loop();
            if !self.view.exporting {
                self.view.notice = Some("Loop off".into());
                unsafe {
                    SetTimer(self.hwnd, 1, 2500, None);
                }
            }
        } else if let Some((start, end)) = self.view.time.ab_loop_bounds() {
            self.view.trim = true;
            self.trim_loop = true;
            self.sync_trim_loop();
            if self.view.ended
                || self.view.time.position() < start
                || self.view.time.position() >= end
            {
                self.view.time.set_position(start);
                self.send(&["seek", &start.to_string(), "absolute+exact"]);
            }
            if !self.view.exporting {
                self.view.notice = Some("Looping selection".into());
                unsafe {
                    SetTimer(self.hwnd, 1, 2500, None);
                }
            }
        }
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
            "Jump to In   ([)".into(),
            "Jump to Out   (])".into(),
            "Loop selection   (L)".into(),
            "Reset trim".into(),
            toggle,
        ];
        let selected = if self.trim_loop { 4 } else { usize::MAX };
        if let Some(index) = dialog::menu(self.hwnd, &labels, selected, None) {
            match index {
                0 => self.mark(Edge::In, self.view.time.position()),
                1 => self.mark(Edge::Out, self.view.time.position()),
                2 => self.jump_to(Edge::In),
                3 => self.jump_to(Edge::Out),
                4 => self.toggle_trim_loop(),
                5 => self.reset_trim(),
                6 => self.set_trim(!self.view.trim),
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
                2 => self.send(&["cycle", "mute"]),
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
        let stem = input.file_stem().unwrap_or_default().to_string_lossy();
        let ext = mode.extension(&input);
        let name = format!("{stem} - clip.{ext}");
        let result = dialog::choose(
            self.hwnd,
            Some((&name, &ext)),
            self.settings.export_dir.as_deref(),
        );
        self.poll();
        let dest = match result {
            Ok(Some(dest)) => dest,
            Ok(None) => return,
            Err(e) => {
                self.view.notice = Some(e);
                return;
            }
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let hwnd = self.hwnd as usize;
        self.view.exporting = true;
        self.view.export_progress = Some(0);
        self.view.notice = Some("Exporting 0%…".into());
        self.export_rx = Some(rx);
        self.export_cancel = Some(cancel);
        std::thread::spawn(move || {
            let tx_progress = tx.clone();
            let result =
                export::run_with_progress(&input, time, mode, &dest, &worker_cancel, move |pct| {
                    let _ = tx_progress.send(ExportEvent::Progress(pct));
                    unsafe {
                        PostMessageW(hwnd as HWND, WAKE, 0, 0);
                    }
                });
            let _ = tx.send(ExportEvent::Done(result));
            unsafe {
                PostMessageW(hwnd as HWND, WAKE, 0, 0);
            }
        });
    }

    fn cancel_export(&mut self) {
        if let Some(cancel) = &self.export_cancel {
            cancel.store(true, Ordering::Relaxed);
            self.view.notice = Some("Cancelling export…".into());
        }
    }

    fn check_export(&mut self) {
        loop {
            let event = match self.export_rx.as_ref().map(|rx| rx.try_recv()) {
                None | Some(Err(std::sync::mpsc::TryRecvError::Empty)) => break,
                Some(Ok(ev)) => ev,
                Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                    ExportEvent::Done(Err("Export worker stopped.".into()))
                }
            };
            match event {
                ExportEvent::Progress(pct) => {
                    let cancelling = self
                        .export_cancel
                        .as_ref()
                        .is_some_and(|c| c.load(Ordering::Relaxed));
                    if !cancelling {
                        self.view.export_progress = Some(pct);
                        self.view.notice = Some(format!("Exporting {pct}%…"));
                    }
                }
                ExportEvent::Done(result) => {
                    self.export_rx = None;
                    self.export_cancel = None;
                    self.view.exporting = false;
                    self.view.export_progress = None;
                    match result {
                        Ok(Outcome::Saved) => {
                            self.view.notice = Some("Clip saved".into());
                            unsafe {
                                SetTimer(self.hwnd, 1, 3500, None);
                            }
                        }
                        Ok(Outcome::Cancelled) => {
                            if !self.close_after_export {
                                self.view.notice = Some("Export cancelled".into());
                                unsafe {
                                    SetTimer(self.hwnd, 1, 2500, None);
                                }
                            }
                        }
                        Err(e) => {
                            self.view.notice = None;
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
                    break;
                }
            }
        }
    }

    fn close(&mut self) {
        if self.view.exporting {
            if self.close_after_export {
                return;
            }
            let choice = unsafe {
                MessageBoxW(
                    self.hwnd,
                    wide("An export is in progress. Cancel the export and close Vane?").as_ptr(),
                    w!("Export in progress"),
                    MB_YESNO | MB_ICONWARNING,
                )
            };
            self.poll();
            if choice != IDYES {
                return;
            }
            if self.view.exporting {
                self.close_after_export = true;
                self.send(&["set", "pause", "yes"]);
                self.cancel_export();
                return;
            }
        }
        if let Some(bounds) = window::bounds(self.hwnd, self.view.fullscreen, &self.placement) {
            self.settings.window = Some(bounds);
        }
        let _ = self.settings.save();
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
            if !self.view.exporting {
                self.view.notice = None;
            }
            if self.trim_loop {
                self.sync_trim_loop();
            }
        } else if !self.view.exporting {
            self.view.notice = Some(
                match edge {
                    Edge::In => "Set In before Out",
                    Edge::Out => "Set Out after In",
                }
                .into(),
            );
        }
    }

    fn drag_to(&mut self, x: f32, y: f32, finish: bool) {
        let Some((action, offset)) = self.drag.as_ref().map(|d| (d.action, d.offset)) else {
            return;
        };
        let layout = window::layout(self.hwnd, &self.view);
        let raw_target = layout.track.fraction(x - offset) * self.view.time.duration();
        let is_handle = matches!(action, Action::Handle(_));
        let target = if let Action::Handle(edge) = action {
            self.view.trim = true;
            if !self.view.exporting {
                self.view.notice = None;
            }
            self.view.time.drag_mark(edge, raw_target)
        } else {
            raw_target
        };
        self.view.time.set_position(target);
        if finish {
            let was_playing = self.drag.take().is_some_and(|d| d.was_playing);
            if is_handle && self.trim_loop {
                self.sync_trim_loop();
            }
            self.send(&["seek", &target.to_string(), "absolute+exact"]);
            if was_playing {
                self.send(&["set", "pause", "no"]);
            }
            unsafe {
                ReleaseCapture();
            }
            self.view.hover = window::layout(self.hwnd, &self.view).hit(x, y);
            window::cursor(&self.view);
        } else {
            let should_seek = self.drag.as_mut().is_some_and(|drag| {
                if drag
                    .last_seek
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(50))
                {
                    drag.last_seek = Some(Instant::now());
                    true
                } else {
                    false
                }
            });
            if should_seek {
                if is_handle && self.trim_loop {
                    self.sync_trim_loop();
                }
                self.send(&["seek", &target.to_string(), "absolute+keyframes"]);
            }
        }
    }

    fn choose_file(&mut self) {
        let result = dialog::choose(self.hwnd, None, None);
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
        let layout = window::layout(self.hwnd, &self.view);
        match layout.hit(x, y) {
            Some(Action::Open) => self.choose_file(),
            Some(Action::Video | Action::Play) => self.toggle(),
            Some(Action::Rate) => self.speed_menu(),
            Some(Action::Export) => self.export(),
            Some(Action::Settings) => self.open_settings(),
            Some(Action::Trim) => self.set_trim(!self.view.trim),
            Some(action @ (Action::Seek | Action::Handle(_))) => {
                let offset = if let Action::Handle(edge) = action {
                    let t = self.view.time;
                    let old = if edge == Edge::In { t.start() } else { t.end() };
                    x - (layout.track.x + layout.track.w * t.fraction(old) as f32)
                } else {
                    0.
                };
                let was_playing = !self.view.paused && !self.view.ended;
                if was_playing {
                    self.send(&["set", "pause", "yes"]);
                }
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.view.hover = Some(action);
                self.drag = Some(DragState {
                    action,
                    offset,
                    was_playing,
                    last_seek: None,
                });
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
            self.player = Some(unsafe {
                Player::new(
                    self.hwnd,
                    self.video,
                    self.settings.hwdec,
                    self.settings.volume,
                    self.settings.muted,
                )?
            });
        }
        let player = self.player.as_ref().unwrap();
        player.send(&["loadfile", &path.to_string_lossy(), "replace"])?;
        player.send(&["set", "ab-loop-a", "no"])?;
        player.send(&["set", "ab-loop-b", "no"])?;
        player.send(&["set", "pause", "no"])?;
        self.trim_loop = false;
        self.view.time = Timeline::default();
        self.view.playing_file = true;
        self.view.ended = false;
        self.view.trim = false;
        self.show_controls();
        self.view.notice = Some("Opening…".into());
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
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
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
        if !ctrl && shift && !repeat {
            if key == self.settings.keys.mark_in {
                self.jump_to(Edge::In);
                return;
            }
            if key == self.settings.keys.mark_out {
                self.jump_to(Edge::Out);
                return;
            }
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
                    BindAction::Trim if !repeat => self.set_trim(!self.view.trim),
                    BindAction::MarkIn if !repeat => self.mark(Edge::In, self.view.time.position()),
                    BindAction::MarkOut if !repeat => {
                        self.mark(Edge::Out, self.view.time.position())
                    }
                    BindAction::Export if !repeat => self.export(),
                    BindAction::Mute if !repeat => self.send(&["cycle", "mute"]),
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
                self.send(&["add", "volume", &delta.to_string()]);
                if self.view.muted {
                    self.send(&["set", "mute", "no"]);
                }
            }
            VK_F11 if !repeat => self.fullscreen(),
            VK_ESCAPE if self.view.fullscreen => self.fullscreen(),
            VK_ESCAPE => self.set_trim(false),
            VK_OEM_4 if !repeat && !ctrl => self.jump_to(Edge::In),
            VK_OEM_6 if !repeat && !ctrl => self.jump_to(Edge::Out),
            VK_L if !repeat && !ctrl => self.toggle_trim_loop(),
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
            let v = &mut self.view;
            match ev {
                Event::Loaded => {
                    if !v.exporting {
                        v.notice = None;
                    }
                }
                Event::Shutdown => {
                    self.player = None;
                    unsafe {
                        DestroyWindow(self.hwnd);
                    }
                    return;
                }
                Event::Failure(e) => {
                    v.playing_file = false;
                    if v.fullscreen {
                        self.fullscreen();
                    }
                    self.view.notice = Some(format!("Cannot play this file. {e}"));
                    self.file = None;
                    unsafe {
                        SetWindowTextW(self.hwnd, w!("Vane"));
                    }
                }
                Event::CommandError(e) => v.notice = Some(e),
                Event::Position(t) => {
                    if self.drag.is_none() {
                        v.time.set_position(t);
                    }
                }
                Event::Duration(d) => {
                    v.time.set_duration(d);
                    if self.trim_loop {
                        self.sync_trim_loop();
                    }
                }
                Event::Speed(s) => v.speed = s,
                Event::Paused(p) => v.paused = p,
                Event::Ended(b) => v.ended = b,
                Event::Volume(n) => {
                    v.volume = n;
                    if n.is_finite() {
                        self.settings.volume = n.round().clamp(0.0, 100.0) as i32;
                    }
                }
                Event::Muted(b) => {
                    v.muted = b;
                    self.settings.muted = b;
                }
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
                if matches!(
                    self.view.notice.as_deref(),
                    Some("Clip saved" | "Export cancelled" | "Looping selection" | "Loop off")
                ) {
                    self.view.notice = None;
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
                    self.toggle();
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
    let settings = Settings::load();
    let view = View {
        mode: settings.export_mode,
        volume: settings.volume as f64,
        muted: settings.muted,
        ..Default::default()
    };
    match window::create(settings.window) {
        Ok((hwnd, video)) => App {
            hwnd,
            video,
            player: None,
            settings,
            requested_speed: 1.0,
            trim_loop: false,
            view,
            file: None,
            drag: None,
            export_rx: None,
            export_cancel: None,
            close_after_export: false,
            placement: WINDOWPLACEMENT::default(),
            hidden_cursor: POINT::default(),
            closing: false,
        }
        .run(),
        Err(e) => unsafe {
            MessageBoxW(null_mut(), wide(&e).as_ptr(), w!("Vane"), MB_ICONERROR);
        },
    }
}
