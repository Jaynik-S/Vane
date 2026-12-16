#![windows_subsystem = "windows"]

mod paint;
mod window;
use kite::{
    player::{Event, Player, WAKE},
    timeline::{Timeline, step_rate},
    ui::View,
};
use std::{path::PathBuf, ptr::null_mut};
use window::wide;
use windows_sys::{
    Win32::{
        Foundation::*,
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

struct App {
    hwnd: HWND,
    video: HWND,
    player: Option<Player>,
    view: View,
    file: Option<PathBuf>,
    closing: bool,
}

impl App {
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
        if !self.view.playing_file {
            return;
        }
        match key {
            VK_SPACE if !repeat => self.toggle(),
            VK_LEFT => self.send(&["seek", "-5", "relative+exact"]),
            VK_RIGHT => self.send(&["seek", "5", "relative+exact"]),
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
                Event::Position(t) => v.time.set_position(t),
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
    match window::create() {
        Ok((hwnd, video)) => App {
            hwnd,
            video,
            player: None,
            view: View::default(),
            file: None,
            closing: false,
        }
        .run(),
        Err(e) => unsafe {
            MessageBoxW(null_mut(), wide(&e).as_ptr(), w!("Kite"), MB_ICONERROR);
        },
    }
}
