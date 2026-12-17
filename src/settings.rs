//! Lightweight persisted user preferences. Stored as plain key=value lines
//! under %APPDATA%\Kite\settings.ini (or KITE_SETTINGS_PATH when set).
use crate::export::Mode;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub const SEEK_STEPS: [f64; 10] = [1., 2., 3., 4., 5., 10., 15., 20., 30., 60.];
pub const SPEED_STEPS: [f64; 6] = [0.05, 0.1, 0.2, 0.25, 0.5, 1.0];
pub const VOLUME_STEPS: [i32; 6] = [1, 2, 5, 10, 15, 20];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub seek_step: f64,
    pub quick_speed: f64,
    pub speed_step: f64,
    pub volume_step: i32,
    pub export_mode: Mode,
    pub export_dir: Option<PathBuf>,
    pub hwdec: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            seek_step: 5.0,
            quick_speed: 2.5,
            speed_step: 0.1,
            volume_step: 5,
            export_mode: Mode::Fast,
            export_dir: None,
            hwdec: true,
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
                _ => (),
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
        format!(
            "seek_step={}\nquick_speed={}\nspeed_step={}\nvolume_step={}\nexport_mode={}\nexport_dir={}\nhwdec={}\n",
            self.seek_step,
            self.quick_speed,
            self.speed_step,
            self.volume_step,
            mode,
            dir,
            self.hwdec,
        )
    }

    pub fn path() -> Option<PathBuf> {
        if let Some(custom) = env::var_os("KITE_SETTINGS_PATH") {
            if !custom.is_empty() {
                return Some(PathBuf::from(custom));
            }
        }
        if let Some(appdata) = env::var_os("APPDATA").or_else(|| env::var_os("LOCALAPPDATA")) {
            return Some(PathBuf::from(appdata).join("Kite").join("settings.ini"));
        }
        env::current_exe()
            .ok()
            .map(|exe| exe.with_file_name("kite-settings.ini"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| Self::load_from(&p).ok())
            .unwrap_or_default()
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
            export_mode: Mode::Precise,
            export_dir: Some(PathBuf::from(r"C:\Videos\Clips")),
            hwdec: false,
        };
        let encoded = s.serialize();
        assert_eq!(Settings::parse(&encoded), s);

        let dir = env::temp_dir().join(format!("kite-settings-test-{}", std::process::id()));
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
}
