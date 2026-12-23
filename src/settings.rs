//! Lightweight persisted user preferences. Stored as plain key=value lines
//! under %APPDATA%\Vane\settings.ini (or VANE_SETTINGS_PATH when set).
use crate::export::Mode;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub const SEEK_STEPS: [f64; 10] = [1., 2., 3., 4., 5., 10., 15., 20., 30., 60.];
pub const SPEED_STEPS: [f64; 6] = [0.05, 0.1, 0.2, 0.25, 0.5, 1.0];
pub const VOLUME_STEPS: [i32; 6] = [1, 2, 5, 10, 15, 20];

// Standard Win32 virtual key codes kept as plain u16 for platform-independent tests.
pub const VK_BACKSPACE: u16 = 0x08;
pub const VK_TAB_KEY: u16 = 0x09;
pub const VK_ENTER: u16 = 0x0D;
pub const VK_SPACE_KEY: u16 = 0x20;
pub const VK_PGUP: u16 = 0x21;
pub const VK_PGDN: u16 = 0x22;
pub const VK_END_KEY: u16 = 0x23;
pub const VK_HOME_KEY: u16 = 0x24;
pub const VK_LEFT_KEY: u16 = 0x25;
pub const VK_UP_KEY: u16 = 0x26;
pub const VK_RIGHT_KEY: u16 = 0x27;
pub const VK_DOWN_KEY: u16 = 0x28;
pub const VK_INSERT_KEY: u16 = 0x2D;
pub const VK_DELETE_KEY: u16 = 0x2E;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindAction {
    Play,
    Rewind,
    Forward,
    QuickSpeed,
    SpeedDown,
    SpeedUp,
    Trim,
    MarkIn,
    MarkOut,
    Export,
    Mute,
    Fullscreen,
}

impl BindAction {
    pub const ALL: [Self; 12] = [
        Self::Play,
        Self::Rewind,
        Self::Forward,
        Self::QuickSpeed,
        Self::SpeedDown,
        Self::SpeedUp,
        Self::Trim,
        Self::MarkIn,
        Self::MarkOut,
        Self::Export,
        Self::Mute,
        Self::Fullscreen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Play => "Play / Pause",
            Self::Rewind => "Rewind",
            Self::Forward => "Fast-forward",
            Self::QuickSpeed => "Quick speed",
            Self::SpeedDown => "Speed down",
            Self::SpeedUp => "Speed up",
            Self::Trim => "Toggle trim",
            Self::MarkIn => "Mark In",
            Self::MarkOut => "Mark Out",
            Self::Export => "Export clip",
            Self::Mute => "Mute",
            Self::Fullscreen => "Fullscreen",
        }
    }

    pub fn config_key(self) -> &'static str {
        match self {
            Self::Play => "key_play",
            Self::Rewind => "key_rewind",
            Self::Forward => "key_forward",
            Self::QuickSpeed => "key_quick_speed",
            Self::SpeedDown => "key_speed_down",
            Self::SpeedUp => "key_speed_up",
            Self::Trim => "key_trim",
            Self::MarkIn => "key_mark_in",
            Self::MarkOut => "key_mark_out",
            Self::Export => "key_export",
            Self::Mute => "key_mute",
            Self::Fullscreen => "key_fullscreen",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keybinds {
    pub play: u16,
    pub rewind: u16,
    pub forward: u16,
    pub quick_speed: u16,
    pub speed_down: u16,
    pub speed_up: u16,
    pub trim: u16,
    pub mark_in: u16,
    pub mark_out: u16,
    pub export: u16,
    pub mute: u16,
    pub fullscreen: u16,
}

impl Default for Keybinds {
    fn default() -> Self {
        Self {
            play: VK_SPACE_KEY,
            rewind: VK_LEFT_KEY,
            forward: VK_RIGHT_KEY,
            quick_speed: b'G' as u16,
            speed_down: b'S' as u16,
            speed_up: b'D' as u16,
            trim: b'T' as u16,
            mark_in: b'I' as u16,
            mark_out: b'O' as u16,
            export: b'E' as u16,
            mute: b'M' as u16,
            fullscreen: b'F' as u16,
        }
    }
}

impl Keybinds {
    pub fn get(self, action: BindAction) -> u16 {
        match action {
            BindAction::Play => self.play,
            BindAction::Rewind => self.rewind,
            BindAction::Forward => self.forward,
            BindAction::QuickSpeed => self.quick_speed,
            BindAction::SpeedDown => self.speed_down,
            BindAction::SpeedUp => self.speed_up,
            BindAction::Trim => self.trim,
            BindAction::MarkIn => self.mark_in,
            BindAction::MarkOut => self.mark_out,
            BindAction::Export => self.export,
            BindAction::Mute => self.mute,
            BindAction::Fullscreen => self.fullscreen,
        }
    }

    fn set_raw(&mut self, action: BindAction, vk: u16) {
        match action {
            BindAction::Play => self.play = vk,
            BindAction::Rewind => self.rewind = vk,
            BindAction::Forward => self.forward = vk,
            BindAction::QuickSpeed => self.quick_speed = vk,
            BindAction::SpeedDown => self.speed_down = vk,
            BindAction::SpeedUp => self.speed_up = vk,
            BindAction::Trim => self.trim = vk,
            BindAction::MarkIn => self.mark_in = vk,
            BindAction::MarkOut => self.mark_out = vk,
            BindAction::Export => self.export = vk,
            BindAction::Mute => self.mute = vk,
            BindAction::Fullscreen => self.fullscreen = vk,
        }
    }

    /// Assigns `vk` to `action`. If another action already uses `vk`, swaps
    /// their bindings so no shortcut silently stops working.
    pub fn rebind(&mut self, action: BindAction, vk: u16) -> bool {
        if !is_bindable_key(vk) {
            return false;
        }
        let previous = self.get(action);
        if previous == vk {
            return true;
        }
        for other in BindAction::ALL {
            if other != action && self.get(other) == vk {
                self.set_raw(other, previous);
            }
        }
        self.set_raw(action, vk);
        true
    }

    pub fn action_for(self, vk: u16) -> Option<BindAction> {
        BindAction::ALL
            .into_iter()
            .find(|&action| self.get(action) == vk)
    }
}

pub fn is_reserved_key(vk: u16) -> bool {
    matches!(
        vk,
        VK_UP_KEY
            | VK_DOWN_KEY
            | VK_HOME_KEY
            | 0x30 // 0
            | 0x7A // F11
            | 0xBB // =
            | 0xBC // ,
            | 0xBD // -
            | 0xBE // .
    )
}

pub fn is_bindable_key(vk: u16) -> bool {
    !is_reserved_key(vk)
        && matches!(
            vk,
            0x41..=0x5A // A..=Z
                | 0x30..=0x39 // 0..=9
                | 0x70..=0x7B // F1..=F12
                | VK_BACKSPACE
                | VK_TAB_KEY
                | VK_ENTER
                | VK_SPACE_KEY
                | VK_PGUP
                | VK_PGDN
                | VK_END_KEY
                | VK_HOME_KEY
                | VK_LEFT_KEY
                | VK_UP_KEY
                | VK_RIGHT_KEY
                | VK_DOWN_KEY
                | VK_INSERT_KEY
                | VK_DELETE_KEY
                | 0xBA..=0xC0 // ; = , - . / `
                | 0xDB..=0xDE // [ \ ] '
        )
}

fn key_name(vk: u16) -> Option<String> {
    let name = match vk {
        0x41..=0x5A | 0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        VK_BACKSPACE => "Backspace".into(),
        VK_TAB_KEY => "Tab".into(),
        VK_ENTER => "Enter".into(),
        VK_SPACE_KEY => "Space".into(),
        VK_PGUP => "PageUp".into(),
        VK_PGDN => "PageDown".into(),
        VK_END_KEY => "End".into(),
        VK_HOME_KEY => "Home".into(),
        VK_LEFT_KEY => "Left".into(),
        VK_UP_KEY => "Up".into(),
        VK_RIGHT_KEY => "Right".into(),
        VK_DOWN_KEY => "Down".into(),
        VK_INSERT_KEY => "Insert".into(),
        VK_DELETE_KEY => "Delete".into(),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => return None,
    };
    Some(name)
}

pub fn key_config_name(vk: u16) -> Option<String> {
    if !is_bindable_key(vk) {
        return None;
    }
    key_name(vk)
}

pub fn key_display(vk: u16) -> String {
    match vk {
        VK_LEFT_KEY => "←".into(),
        VK_RIGHT_KEY => "→".into(),
        VK_UP_KEY => "↑".into(),
        VK_DOWN_KEY => "↓".into(),
        VK_BACKSPACE => "Bksp".into(),
        VK_PGUP => "PgUp".into(),
        VK_PGDN => "PgDn".into(),
        VK_INSERT_KEY => "Ins".into(),
        VK_DELETE_KEY => "Del".into(),
        _ => key_name(vk).unwrap_or_else(|| "—".into()),
    }
}

pub fn parse_key(text: &str) -> Option<u16> {
    let t = text.trim();
    if t.len() == 1 {
        let ch = t.as_bytes()[0].to_ascii_uppercase();
        return match ch {
            b'A'..=b'Z' | b'0'..=b'9' => Some(ch as u16),
            b';' => Some(0xBA),
            b'=' => Some(0xBB),
            b',' => Some(0xBC),
            b'-' => Some(0xBD),
            b'.' => Some(0xBE),
            b'/' => Some(0xBF),
            b'`' => Some(0xC0),
            b'[' => Some(0xDB),
            b'\\' => Some(0xDC),
            b']' => Some(0xDD),
            b'\'' => Some(0xDE),
            _ => None,
        };
    }
    let upper = t.to_ascii_uppercase();
    if let Some(num) = upper.strip_prefix('F') {
        if let Ok(n) = num.parse::<u16>() {
            if (1..=12).contains(&n) {
                return Some(0x6F + n);
            }
        }
    }
    match upper.as_str() {
        "BACKSPACE" | "BKSP" => Some(VK_BACKSPACE),
        "TAB" => Some(VK_TAB_KEY),
        "ENTER" | "RETURN" => Some(VK_ENTER),
        "SPACE" => Some(VK_SPACE_KEY),
        "PAGEUP" | "PGUP" => Some(VK_PGUP),
        "PAGEDOWN" | "PGDN" => Some(VK_PGDN),
        "END" => Some(VK_END_KEY),
        "HOME" => Some(VK_HOME_KEY),
        "LEFT" => Some(VK_LEFT_KEY),
        "UP" => Some(VK_UP_KEY),
        "RIGHT" => Some(VK_RIGHT_KEY),
        "DOWN" => Some(VK_DOWN_KEY),
        "INSERT" | "INS" => Some(VK_INSERT_KEY),
        "DELETE" | "DEL" => Some(VK_DELETE_KEY),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl WindowBounds {
    pub fn clamp_to_work_area(
        self,
        work_left: i32,
        work_top: i32,
        work_right: i32,
        work_bottom: i32,
        min_w: i32,
        min_h: i32,
    ) -> Self {
        let work_w = work_right.saturating_sub(work_left).max(1);
        let work_h = work_bottom.saturating_sub(work_top).max(1);
        let min_w = min_w.max(1).min(work_w);
        let min_h = min_h.max(1).min(work_h);
        let width = self.width.clamp(min_w, work_w);
        let height = self.height.clamp(min_h, work_h);
        let max_x = work_right.saturating_sub(width).max(work_left);
        let max_y = work_bottom.saturating_sub(height).max(work_top);
        Self {
            x: self.x.clamp(work_left, max_x),
            y: self.y.clamp(work_top, max_y),
            width,
            height,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub seek_step: f64,
    pub quick_speed: f64,
    pub speed_step: f64,
    pub volume_step: i32,
    pub volume: i32,
    pub muted: bool,
    pub window: Option<WindowBounds>,
    pub export_mode: Mode,
    pub export_dir: Option<PathBuf>,
    pub hwdec: bool,
    pub keys: Keybinds,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            seek_step: 5.0,
            quick_speed: 2.5,
            speed_step: 0.1,
            volume_step: 5,
            volume: 100,
            muted: false,
            window: None,
            export_mode: Mode::Fast,
            export_dir: None,
            hwdec: true,
            keys: Keybinds::default(),
        }
    }
}

pub fn round_hundredths(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn step_list(values: &[f64], current: f64, up: bool) -> f64 {
    if up {
        values
            .iter()
            .copied()
            .find(|&v| v > current + 0.001)
            .unwrap_or(*values.last().unwrap())
    } else {
        values
            .iter()
            .rev()
            .copied()
            .find(|&v| v < current - 0.001)
            .unwrap_or(values[0])
    }
}

impl Settings {
    pub fn clamp(mut self) -> Self {
        self.seek_step = if self.seek_step.is_finite() {
            round_hundredths(self.seek_step).clamp(1.0, 60.0)
        } else {
            5.0
        };
        self.quick_speed = if self.quick_speed.is_finite() {
            round_hundredths(self.quick_speed).clamp(0.25, 4.0)
        } else {
            2.5
        };
        self.speed_step = if self.speed_step.is_finite() {
            round_hundredths(self.speed_step).clamp(0.05, 1.0)
        } else {
            0.1
        };
        self.volume_step = self.volume_step.clamp(1, 25);
        self.volume = self.volume.clamp(0, 100);
        if self.window.is_some_and(|b| b.width <= 0 || b.height <= 0) {
            self.window = None;
        }
        if self
            .export_dir
            .as_ref()
            .is_some_and(|p| p.as_os_str().is_empty())
        {
            self.export_dir = None;
        }
        self
    }

    pub fn step_seek(&mut self, up: bool) {
        self.seek_step = step_list(&SEEK_STEPS, self.seek_step, up);
    }

    pub fn step_quick_speed(&mut self, up: bool) {
        let delta = if up { 0.25 } else { -0.25 };
        // Snap cleanly to quarter-steps when stepping in the UI.
        let snapped = ((self.quick_speed * 4.0).round() / 4.0) + delta;
        self.quick_speed = round_hundredths(snapped).clamp(0.25, 4.0);
    }

    pub fn step_speed_increment(&mut self, up: bool) {
        self.speed_step = step_list(&SPEED_STEPS, self.speed_step, up);
    }

    pub fn step_volume(&mut self, up: bool) {
        self.volume_step = if up {
            VOLUME_STEPS
                .into_iter()
                .find(|&v| v > self.volume_step)
                .unwrap_or(*VOLUME_STEPS.last().unwrap())
        } else {
            VOLUME_STEPS
                .into_iter()
                .rev()
                .find(|&v| v < self.volume_step)
                .unwrap_or(VOLUME_STEPS[0])
        };
    }

    pub fn toggle_quick_speed(&self, current: f64) -> f64 {
        if (current - self.quick_speed).abs() < 0.01 {
            1.0
        } else {
            self.quick_speed
        }
    }

    pub fn adjust_speed(&self, current: f64, faster: bool) -> f64 {
        let delta = if faster {
            self.speed_step
        } else {
            -self.speed_step
        };
        round_hundredths(current + delta).clamp(0.25, 4.0)
    }

    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        let (mut win_x, mut win_y, mut win_w, mut win_h) = (None, None, None, None);
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "seek_step" => {
                    if let Ok(n) = value.parse::<f64>() {
                        s.seek_step = n;
                    }
                }
                "quick_speed" => {
                    if let Ok(n) = value.parse::<f64>() {
                        s.quick_speed = n;
                    }
                }
                "speed_step" => {
                    if let Ok(n) = value.parse::<f64>() {
                        s.speed_step = n;
                    }
                }
                "volume_step" => {
                    if let Ok(n) = value.parse::<i32>() {
                        s.volume_step = n;
                    }
                }
                "volume" => {
                    if let Ok(n) = value.parse::<f64>() {
                        if n.is_finite() {
                            s.volume = n.round().clamp(0.0, 100.0) as i32;
                        }
                    }
                }
                "muted" => match value.to_ascii_lowercase().as_str() {
                    "true" | "1" | "yes" | "on" => s.muted = true,
                    "false" | "0" | "no" | "off" => s.muted = false,
                    _ => (),
                },
                "window_x" => {
                    if let Ok(n) = value.parse::<i32>() {
                        win_x = Some(n);
                    }
                }
                "window_y" => {
                    if let Ok(n) = value.parse::<i32>() {
                        win_y = Some(n);
                    }
                }
                "window_width" => {
                    if let Ok(n) = value.parse::<i32>() {
                        win_w = Some(n);
                    }
                }
                "window_height" => {
                    if let Ok(n) = value.parse::<i32>() {
                        win_h = Some(n);
                    }
                }
                "export_mode" => match value.to_ascii_lowercase().as_str() {
                    "fast" => s.export_mode = Mode::Fast,
                    "precise" => s.export_mode = Mode::Precise,
                    _ => (),
                },
                "export_dir" => {
                    s.export_dir = (!value.is_empty()).then(|| PathBuf::from(value));
                }
                "hwdec" => match value.to_ascii_lowercase().as_str() {
                    "true" | "1" | "yes" | "on" => s.hwdec = true,
                    "false" | "0" | "no" | "off" => s.hwdec = false,
                    _ => (),
                },
                other => {
                    if let Some(action) = BindAction::ALL
                        .into_iter()
                        .find(|a| a.config_key() == other)
                    {
                        if let Some(vk) = parse_key(value) {
                            s.keys.rebind(action, vk);
                        }
                    }
                }
            }
        }
        if let (Some(x), Some(y), Some(width), Some(height)) = (win_x, win_y, win_w, win_h) {
            if width > 0 && height > 0 {
                s.window = Some(WindowBounds {
                    x,
                    y,
                    width,
                    height,
                });
            }
        }
        s.clamp()
    }

    pub fn serialize(&self) -> String {
        let mode = match self.export_mode {
            Mode::Fast => "fast",
            Mode::Precise => "precise",
        };
        let dir = self
            .export_dir
            .as_ref()
            .map(|p| p.to_string_lossy().replace(['\r', '\n'], ""))
            .unwrap_or_default();
        let mut out = format!(
            "seek_step={}\nquick_speed={}\nspeed_step={}\nvolume_step={}\nvolume={}\nmuted={}\nexport_mode={}\nexport_dir={}\nhwdec={}\n",
            self.seek_step,
            self.quick_speed,
            self.speed_step,
            self.volume_step,
            self.volume,
            self.muted,
            mode,
            dir,
            self.hwdec,
        );
        if let Some(b) = self.window {
            out.push_str(&format!(
                "window_x={}\nwindow_y={}\nwindow_width={}\nwindow_height={}\n",
                b.x, b.y, b.width, b.height
            ));
        }
        for action in BindAction::ALL {
            if let Some(name) = key_config_name(self.keys.get(action)) {
                out.push_str(&format!("{}={name}\n", action.config_key()));
            }
        }
        out
    }

    pub fn path() -> Option<PathBuf> {
        if let Some(custom) =
            env::var_os("VANE_SETTINGS_PATH").or_else(|| env::var_os("KITE_SETTINGS_PATH"))
        {
            if !custom.is_empty() {
                return Some(PathBuf::from(custom));
            }
        }
        if let Some(appdata) = env::var_os("APPDATA").or_else(|| env::var_os("LOCALAPPDATA")) {
            return Some(PathBuf::from(appdata).join("Vane").join("settings.ini"));
        }
        env::current_exe()
            .ok()
            .map(|exe| exe.with_file_name("vane-settings.ini"))
    }

    pub fn load() -> Self {
        if let Some(p) = Self::path() {
            if let Ok(loaded) = Self::load_from(&p) {
                return loaded;
            }
        }
        // Gracefully migrate legacy %APPDATA%\Kite\settings.ini if present.
        if env::var_os("VANE_SETTINGS_PATH").is_none()
            && env::var_os("KITE_SETTINGS_PATH").is_none()
        {
            if let Some(appdata) = env::var_os("APPDATA").or_else(|| env::var_os("LOCALAPPDATA")) {
                let legacy = PathBuf::from(appdata).join("Kite").join("settings.ini");
                if let Ok(loaded) = Self::load_from(&legacy) {
                    return loaded;
                }
            }
        }
        Self::default()
    }

    pub fn load_from(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        Ok(Self::parse(&text))
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or_else(|| "Cannot locate settings path.".to_string())?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let temp = path.with_extension(format!("tmp-{}", std::process::id()));
        fs::write(&temp, self.serialize()).map_err(|e| e.to_string())?;
        if fs::rename(&temp, path).is_err() {
            fs::write(path, self.serialize()).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&temp);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_clamping() {
        let mut s = Settings {
            seek_step: 15.0,
            quick_speed: 2.25,
            speed_step: 0.2,
            volume_step: 10,
            volume: 65,
            muted: true,
            window: Some(WindowBounds {
                x: 120,
                y: 80,
                width: 1280,
                height: 720,
            }),
            export_mode: Mode::Precise,
            export_dir: Some(PathBuf::from(r"C:\Videos\Clips")),
            hwdec: false,
            keys: Keybinds::default(),
        };
        s.keys.rebind(BindAction::QuickSpeed, b'Q' as u16);
        let encoded = s.serialize();
        assert_eq!(Settings::parse(&encoded), s);

        let dir = env::temp_dir().join(format!("vane-settings-test-{}", std::process::id()));
        let file = dir.join("settings.ini");
        s.save_to(&file).unwrap();
        assert_eq!(Settings::load_from(&file).unwrap(), s);
        let _ = fs::remove_file(&file);
        let _ = fs::remove_dir(&dir);

        let clamped = Settings::parse(
            "seek_step=999\nquick_speed=0.01\nspeed_step=-2\nvolume_step=0\nexport_mode=bogus\nhwdec=off\n",
        );
        assert_eq!(clamped.seek_step, 60.0);
        assert_eq!(clamped.quick_speed, 0.25);
        assert_eq!(clamped.speed_step, 0.05);
        assert_eq!(clamped.volume_step, 1);
        assert_eq!(clamped.volume, 100);
        assert!(!clamped.muted);
        assert_eq!(clamped.window, None);
        assert_eq!(clamped.export_mode, Mode::Fast);
        assert!(!clamped.hwdec);

        s.step_seek(true);
        assert_eq!(s.seek_step, 20.0);
        s.step_quick_speed(true);
        assert_eq!(s.quick_speed, 2.5);
        s.step_speed_increment(false);
        assert_eq!(s.speed_step, 0.1);
        s.step_volume(false);
        assert_eq!(s.volume_step, 5);
    }

    #[test]
    fn volume_muted_and_window_bounds_parsing() {
        let neg = Settings::parse("volume=-15\nmuted=yes\n");
        assert_eq!(neg.volume, 0);
        assert!(neg.muted);

        let high = Settings::parse("volume=150\nmuted=0\n");
        assert_eq!(high.volume, 100);
        assert!(!high.muted);

        let frac = Settings::parse("volume=75.6\nmuted=on\n");
        assert_eq!(frac.volume, 76);
        assert!(frac.muted);

        let partial = Settings::parse("window_x=10\nwindow_y=20\nwindow_width=800\n");
        assert_eq!(partial.window, None);

        let zero_dim =
            Settings::parse("window_x=10\nwindow_y=20\nwindow_width=0\nwindow_height=600\n");
        assert_eq!(zero_dim.window, None);

        let neg_dim =
            Settings::parse("window_x=10\nwindow_y=20\nwindow_width=800\nwindow_height=-10\n");
        assert_eq!(neg_dim.window, None);

        let clamped_struct = Settings {
            volume: -5,
            window: Some(WindowBounds {
                x: 0,
                y: 0,
                width: 800,
                height: 0,
            }),
            ..Settings::default()
        }
        .clamp();
        assert_eq!(clamped_struct.volume, 0);
        assert_eq!(clamped_struct.window, None);
    }

    #[test]
    fn window_bounds_clamp_to_work_area() {
        // Offscreen right/bottom coordinates are pulled back inside work area.
        let offscreen = WindowBounds {
            x: 2500,
            y: 1800,
            width: 1000,
            height: 700,
        }
        .clamp_to_work_area(0, 0, 1920, 1040, 740, 426);
        assert_eq!(
            offscreen,
            WindowBounds {
                x: 920,
                y: 340,
                width: 1000,
                height: 700,
            }
        );

        // Negative multi-monitor coordinates stay valid on a left secondary display.
        let secondary = WindowBounds {
            x: -2200,
            y: -100,
            width: 960,
            height: 664,
        }
        .clamp_to_work_area(-1920, 0, 0, 1040, 740, 426);
        assert_eq!(
            secondary,
            WindowBounds {
                x: -1920,
                y: 0,
                width: 960,
                height: 664,
            }
        );

        // Oversized window is shrunk to the work area.
        let oversized = WindowBounds {
            x: 100,
            y: 100,
            width: 3000,
            height: 2000,
        }
        .clamp_to_work_area(0, 0, 1920, 1040, 740, 426);
        assert_eq!(
            oversized,
            WindowBounds {
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            }
        );

        // Undersized window is grown to minimum dimensions.
        let undersized = WindowBounds {
            x: 50,
            y: 60,
            width: 200,
            height: 150,
        }
        .clamp_to_work_area(0, 0, 1920, 1040, 740, 426);
        assert_eq!(
            undersized,
            WindowBounds {
                x: 50,
                y: 60,
                width: 740,
                height: 426,
            }
        );
    }

    #[test]
    fn quick_speed_toggle_and_incremental_adjust() {
        let s = Settings::default();
        assert_eq!(s.toggle_quick_speed(1.0), 2.5);
        assert_eq!(s.toggle_quick_speed(2.5), 1.0);
        assert_eq!(s.toggle_quick_speed(1.5), 2.5);
        assert_eq!(s.adjust_speed(1.0, true), 1.1);
        assert_eq!(s.adjust_speed(1.1, true), 1.2);
        assert_eq!(s.adjust_speed(1.2, true), 1.3);
        assert_eq!(s.adjust_speed(0.3, false), 0.25);
        assert_eq!(s.adjust_speed(3.95, true), 4.0);
    }

    #[test]
    fn keybind_rebind_swaps_conflicts_and_parses_names() {
        let mut keys = Keybinds::default();
        assert_eq!(keys.action_for(b'G' as u16), Some(BindAction::QuickSpeed));
        // Rebinding QuickSpeed to 'S' swaps with SpeedDown.
        assert!(keys.rebind(BindAction::QuickSpeed, b'S' as u16));
        assert_eq!(keys.quick_speed, b'S' as u16);
        assert_eq!(keys.speed_down, b'G' as u16);
        // Rejects non-bindable keys like Escape (0x1B) or Shift (0x10).
        assert!(!keys.rebind(BindAction::Play, 0x1B));
        assert!(!keys.rebind(BindAction::Play, 0x10));
        assert_eq!(parse_key("Space"), Some(VK_SPACE_KEY));
        assert_eq!(parse_key("Left"), Some(VK_LEFT_KEY));
        assert_eq!(parse_key("f11"), Some(0x7A));
        assert_eq!(key_display(VK_LEFT_KEY), "←");
    }

    #[test]
    fn reserved_keys_cannot_be_bound_and_adjacent_keys_remain_bindable() {
        let reserved = [
            (VK_UP_KEY, "↑"),
            (VK_DOWN_KEY, "↓"),
            (0xBC, ","),
            (0xBE, "."),
            (VK_HOME_KEY, "Home"),
            (0x30, "0"),
            (0xBD, "-"),
            (0xBB, "="),
            (0x7A, "F11"),
        ];
        let mut keys = Keybinds::default();
        for (vk, display) in reserved {
            assert!(is_reserved_key(vk), "expected 0x{vk:02X} to be reserved");
            assert!(
                !is_bindable_key(vk),
                "expected 0x{vk:02X} not to be bindable"
            );
            assert!(
                !keys.rebind(BindAction::Play, vk),
                "expected rebind to reject 0x{vk:02X}"
            );
            assert_eq!(key_display(vk), display);
        }
        assert_eq!(keys, Keybinds::default());

        let parsed = Settings::parse(
            "key_play=Up\nkey_mute=F11\nkey_trim=,\nkey_export=.\nkey_rewind=Home\nkey_forward=0\nkey_speed_down=-\nkey_speed_up==\nkey_fullscreen=Down\n",
        );
        assert_eq!(parsed.keys, Keybinds::default());

        let adjacent = [
            0x31,         // 1
            0x39,         // 9
            0x79,         // F10
            0x7B,         // F12
            0xBA,         // ;
            0xBF,         // /
            VK_END_KEY,   // End
            VK_LEFT_KEY,  // Left
            VK_RIGHT_KEY, // Right
        ];
        for vk in adjacent {
            assert!(
                !is_reserved_key(vk),
                "expected 0x{vk:02X} not to be reserved"
            );
            assert!(is_bindable_key(vk), "expected 0x{vk:02X} to be bindable");
            let mut k = Keybinds::default();
            assert!(k.rebind(BindAction::Mute, vk));
            assert_eq!(k.mute, vk);
        }
    }
}
