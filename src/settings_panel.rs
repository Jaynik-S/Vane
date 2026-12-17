//! Compact, Sundial-styled floating settings panel.
use crate::{canvas::Canvas, dialog, window};
use kite::{
    export::Mode,
    settings::{SEEK_STEPS, SPEED_STEPS, Settings, VOLUME_STEPS},
    timeline::format_speed,
    ui::Rect,
};
use std::{
    path::Path,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const WIDTH: f32 = 342.;
const HEIGHT: f32 = 368.;
const RIGHT_X: f32 = 204.;
const RIGHT_W: f32 = 120.;
const CTRL_H: f32 = 24.;

const BG: u32 = 0xff1c100b;
const SILK: [(f32, u32); 3] = [(0.0, 0xff22140d), (0.5, 0xff200e14), (1.0, 0xff32180d)];
const SHEEN: [(f32, u32); 2] = [(0.0, 0x18ffd29a), (1.0, 0x00ffd29a)];
const BORDER: u32 = 0x48ffd29a;
const DIVIDER: u32 = 0x20ffd29a;

const FG: u32 = 0xfffff7e8;
const LABEL: u32 = 0xfff0e4d4;
const SECTION: u32 = 0xffa88d73;
const HINT: u32 = 0xff9b846f;
const FAINT: u32 = 0xff7c6756;
const BRASS: u32 = 0xffffd29a;
const BRASS_HOT: u32 = 0xffffebb8;
const DISABLED: u32 = 0x55b39e8a;

const PILL_IDLE: u32 = 0x1affd29a;
const PILL_HOT: u32 = 0x32ffd29a;
const ACTIVE_BG: u32 = 0x30ff9d47;
const ACTIVE_BORDER: u32 = 0x70ffd29a;
const SWITCH_OFF: u32 = 0x22fff4d9;
const SWITCH_ON: u32 = 0x4cff9d47;
const SWITCH_ON_HOT: u32 = 0x62ff9d47;
const SWITCH_KNOB_OFF: u32 = 0xffc7b5a3;
const GLOW: u32 = 0x44ff9d47;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Close,
    SeekDown,
    SeekUp,
    QuickDown,
    QuickUp,
    StepDown,
    StepUp,
    VolDown,
    VolUp,
    ModeFast,
    ModePrecise,
    FolderPick,
    FolderClear,
    Hwdec,
    Reset,
}

fn row_y(section_start: f32, index: usize) -> f32 {
    section_start + index as f32 * 33.
}

fn stepper_rects(y: f32) -> (Rect, Rect, Rect) {
    let top = y + (32. - CTRL_H) / 2.;
    let minus = Rect {
        x: RIGHT_X,
        y: top,
        w: 24.,
        h: CTRL_H,
    };
    let value = Rect {
        x: RIGHT_X + 24.,
        y: top,
        w: RIGHT_W - 48.,
        h: CTRL_H,
    };
    let plus = Rect {
        x: RIGHT_X + RIGHT_W - 24.,
        y: top,
        w: 24.,
        h: CTRL_H,
    };
    (minus, value, plus)
}

fn folder_label(path: &Path) -> String {
    path.file_name()
        .filter(|n| !n.is_empty())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn format_seconds(sec: f64) -> String {
    let r = (sec * 100.).round() / 100.;
    let s = format!("{r:.2}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed} s")
}

struct PanelState<'a> {
    settings: Settings,
    hover: Option<Control>,
    done: bool,
    picking_folder: bool,
    scale: f32,
    on_change: &'a mut dyn FnMut(&Settings),
}

impl PanelState<'_> {
    fn targets(&self) -> Vec<(Control, Rect)> {
        use Control::*;
        let mut out = Vec::with_capacity(16);
        out.push((Close, Rect::centered(WIDTH - 22., 23., 24., 24.)));

        for (i, (down, up)) in [
            (SeekDown, SeekUp),
            (QuickDown, QuickUp),
            (StepDown, StepUp),
            (VolDown, VolUp),
        ]
        .into_iter()
        .enumerate()
        {
            let (m, _, p) = stepper_rects(row_y(70., i));
            out.push((down, m));
            out.push((up, p));
        }

        let mode_top = row_y(235., 0) + (32. - CTRL_H) / 2.;
        out.push((
            ModeFast,
            Rect {
                x: RIGHT_X,
                y: mode_top,
                w: RIGHT_W / 2.,
                h: CTRL_H,
            },
        ));
        out.push((
            ModePrecise,
            Rect {
                x: RIGHT_X + RIGHT_W / 2.,
                y: mode_top,
                w: RIGHT_W / 2.,
                h: CTRL_H,
            },
        ));

        let folder_top = row_y(235., 1) + (32. - CTRL_H) / 2.;
        if self.settings.export_dir.is_some() {
            out.push((
                FolderPick,
                Rect {
                    x: RIGHT_X,
                    y: folder_top,
                    w: RIGHT_W - 26.,
                    h: CTRL_H,
                },
            ));
            out.push((
                FolderClear,
                Rect {
                    x: RIGHT_X + RIGHT_W - 22.,
                    y: folder_top,
                    w: 22.,
                    h: CTRL_H,
                },
            ));
        } else {
            out.push((
                FolderPick,
                Rect {
                    x: RIGHT_X,
                    y: folder_top,
                    w: RIGHT_W,
                    h: CTRL_H,
                },
            ));
        }

        let hw_top = row_y(235., 2) + (32. - 20.) / 2.;
        out.push((
            Hwdec,
            Rect {
                x: RIGHT_X + RIGHT_W - 38.,
                y: hw_top,
                w: 38.,
                h: 20.,
            },
        ));

        out.push((
            Reset,
            Rect {
                x: 16.,
                y: 342.,
                w: 94.,
                h: 22.,
            },
        ));
        out
    }

    fn hit(&self, x: f32, y: f32) -> Option<Control> {
        self.targets()
            .into_iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(c, _)| c)
    }

    fn draw_stepper(
        &self,
        c: &mut Canvas,
        y: f32,
        value: String,
        controls: (Control, Control),
        enabled: (bool, bool),
    ) {
        let (m, v, p) = stepper_rects(y);
        for (ctrl, rect, active, plus) in [
            (controls.0, m, enabled.0, false),
            (controls.1, p, enabled.1, true),
        ] {
            let hot = active && self.hover == Some(ctrl);
            c.rounded(rect, 5., if hot { PILL_HOT } else { PILL_IDLE });
            let (cx, cy) = rect.center();
            let col = if !active {
                DISABLED
            } else if hot {
                BRASS_HOT
            } else {
                FG
            };
            c.line([(cx - 4.2, cy), (cx + 4.2, cy)], 1.5, col);
            if plus {
                c.line([(cx, cy - 4.2), (cx, cy + 4.2)], 1.5, col);
            }
        }
        c.text(v, value, 13., 600, BRASS);
    }

    fn paint(&self, hwnd: HWND) {
        use Control::*;
        Canvas::paint(hwnd, WIDTH, HEIGHT, 0., self.scale, BG, |c| {
            // Sundial silk backdrop, subtle top sheen, and crisp 1px bronze perimeter.
            c.gradient_rect(
                Rect {
                    x: 0.,
                    y: 0.,
                    w: WIDTH,
                    h: HEIGHT,
                },
                false,
                &SILK,
            );
            c.gradient_rect(
                Rect {
                    x: 0.,
                    y: 0.,
                    w: WIDTH,
                    h: 22.,
                },
                true,
                &SHEEN,
            );
            c.rounded_stroke(
                Rect {
                    x: 0.5,
                    y: 0.5,
                    w: WIDTH - 1.,
                    h: HEIGHT - 1.,
                },
                7.5,
                1.0,
                BORDER,
            );

            // Header.
            c.text_aligned(
                Rect {
                    x: 18.,
                    y: 10.,
                    w: 180.,
                    h: 26.,
                },
                "Settings",
                14.5,
                600,
                FG,
                DT_LEFT,
            );
            let close_r = Rect::centered(WIDTH - 22., 23., 24., 24.);
            let close_hot = self.hover == Some(Close);
            if close_hot {
                c.rounded(close_r, 5., PILL_HOT);
            }
            let (cx, cy) = close_r.center();
            let close_col = if close_hot { BRASS_HOT } else { HINT };
            c.line([(cx - 4.2, cy - 4.2), (cx + 4.2, cy + 4.2)], 1.5, close_col);
            c.line([(cx + 4.2, cy - 4.2), (cx - 4.2, cy + 4.2)], 1.5, close_col);
            c.line([(14., 44.), (WIDTH - 14., 44.)], 1.0, DIVIDER);

            // Section 1: Playback.
            c.text_aligned(
                Rect {
                    x: 18.,
                    y: 52.,
                    w: 140.,
                    h: 16.,
                },
                "PLAYBACK",
                10.,
                600,
                SECTION,
                DT_LEFT,
            );
            for (i, (label, hint)) in [
                ("Seek step", "← / →"),
                ("Quick speed", "G"),
                ("Speed step", "S / D"),
                ("Volume step", "↑ / ↓"),
            ]
            .into_iter()
            .enumerate()
            {
                let y = row_y(70., i);
                c.text_aligned(
                    Rect {
                        x: 18.,
                        y,
                        w: 112.,
                        h: 32.,
                    },
                    label,
                    13.,
                    500,
                    LABEL,
                    DT_LEFT,
                );
                c.text_aligned(
                    Rect {
                        x: 126.,
                        y,
                        w: 66.,
                        h: 32.,
                    },
                    hint,
                    11.5,
                    500,
                    HINT,
                    DT_RIGHT,
                );
            }
            self.draw_stepper(
                c,
                row_y(70., 0),
                format_seconds(self.settings.seek_step),
                (SeekDown, SeekUp),
                (
                    self.settings.seek_step > SEEK_STEPS[0] + 0.001,
                    self.settings.seek_step < *SEEK_STEPS.last().unwrap() - 0.001,
                ),
            );
            self.draw_stepper(
                c,
                row_y(70., 1),
                format_speed(self.settings.quick_speed),
                (QuickDown, QuickUp),
                (
                    self.settings.quick_speed > 0.26,
                    self.settings.quick_speed < 3.99,
                ),
            );
            self.draw_stepper(
                c,
                row_y(70., 2),
                format_speed(self.settings.speed_step),
                (StepDown, StepUp),
                (
                    self.settings.speed_step > SPEED_STEPS[0] + 0.001,
                    self.settings.speed_step < *SPEED_STEPS.last().unwrap() - 0.001,
                ),
            );
            self.draw_stepper(
                c,
                row_y(70., 3),
                format!("{}%", self.settings.volume_step),
                (VolDown, VolUp),
                (
                    self.settings.volume_step > VOLUME_STEPS[0],
                    self.settings.volume_step < *VOLUME_STEPS.last().unwrap(),
                ),
            );

            c.line([(14., 209.), (WIDTH - 14., 209.)], 1.0, DIVIDER);

            // Section 2: Output & Engine.
            c.text_aligned(
                Rect {
                    x: 18.,
                    y: 217.,
                    w: 140.,
                    h: 16.,
                },
                "OUTPUT",
                10.,
                600,
                SECTION,
                DT_LEFT,
            );
            for (i, label) in ["Export mode", "Export folder", "Hardware decode"]
                .into_iter()
                .enumerate()
            {
                let y = row_y(235., i);
                c.text_aligned(
                    Rect {
                        x: 18.,
                        y,
                        w: 170.,
                        h: 32.,
                    },
                    label,
                    13.,
                    500,
                    LABEL,
                    DT_LEFT,
                );
            }

            // Segmented export mode toggle.
            let mode_top = row_y(235., 0) + (32. - CTRL_H) / 2.;
            let seg = Rect {
                x: RIGHT_X,
                y: mode_top,
                w: RIGHT_W,
                h: CTRL_H,
            };
            c.rounded(seg, 6., PILL_IDLE);
            for (ctrl, mode, x, text) in [
                (ModeFast, Mode::Fast, RIGHT_X, "Fast"),
                (
                    ModePrecise,
                    Mode::Precise,
                    RIGHT_X + RIGHT_W / 2.,
                    "Precise",
                ),
            ] {
                let r = Rect {
                    x,
                    y: mode_top,
                    w: RIGHT_W / 2.,
                    h: CTRL_H,
                };
                let active = self.settings.export_mode == mode;
                let hot = self.hover == Some(ctrl);
                if active {
                    c.rounded(r, 5.5, ACTIVE_BG);
                    c.rounded_stroke(
                        Rect {
                            x: r.x + 0.5,
                            y: r.y + 0.5,
                            w: r.w - 1.,
                            h: r.h - 1.,
                        },
                        5.5,
                        1.0,
                        ACTIVE_BORDER,
                    );
                } else if hot {
                    c.rounded(r, 5.5, PILL_HOT);
                }
                c.text(
                    r,
                    text,
                    12.,
                    if active { 600 } else { 500 },
                    if active {
                        BRASS
                    } else if hot {
                        FG
                    } else {
                        HINT
                    },
                );
            }

            // Export folder picker + optional clear button.
            let folder_top = row_y(235., 1) + (32. - CTRL_H) / 2.;
            let has_dir = self.settings.export_dir.is_some();
            let pick_r = Rect {
                x: RIGHT_X,
                y: folder_top,
                w: if has_dir { RIGHT_W - 26. } else { RIGHT_W },
                h: CTRL_H,
            };
            let pick_hot = self.hover == Some(FolderPick);
            c.rounded(pick_r, 5.5, if pick_hot { PILL_HOT } else { PILL_IDLE });
            let dir_text = self
                .settings
                .export_dir
                .as_deref()
                .map(folder_label)
                .unwrap_or_else(|| "Same as video".into());
            c.text(
                Rect {
                    x: pick_r.x + 6.,
                    y: pick_r.y,
                    w: (pick_r.w - 12.).max(1.),
                    h: pick_r.h,
                },
                dir_text,
                12.,
                if has_dir { 600 } else { 500 },
                if pick_hot {
                    BRASS_HOT
                } else if has_dir {
                    BRASS
                } else {
                    HINT
                },
            );
            if has_dir {
                let clr = Rect {
                    x: RIGHT_X + RIGHT_W - 22.,
                    y: folder_top,
                    w: 22.,
                    h: CTRL_H,
                };
                let clr_hot = self.hover == Some(FolderClear);
                c.rounded(clr, 5.5, if clr_hot { PILL_HOT } else { PILL_IDLE });
                let (x, y) = clr.center();
                let col = if clr_hot { BRASS_HOT } else { HINT };
                c.line([(x - 3.4, y - 3.4), (x + 3.4, y + 3.4)], 1.4, col);
                c.line([(x + 3.4, y - 3.4), (x - 3.4, y + 3.4)], 1.4, col);
            }

            // Hardware decode pill switch.
            let hw_top = row_y(235., 2) + (32. - 20.) / 2.;
            let sw = Rect {
                x: RIGHT_X + RIGHT_W - 38.,
                y: hw_top,
                w: 38.,
                h: 20.,
            };
            let sw_hot = self.hover == Some(Hwdec);
            if self.settings.hwdec {
                c.rounded(sw, 10., if sw_hot { SWITCH_ON_HOT } else { SWITCH_ON });
                c.rounded_stroke(
                    Rect {
                        x: sw.x + 0.5,
                        y: sw.y + 0.5,
                        w: sw.w - 1.,
                        h: sw.h - 1.,
                    },
                    9.5,
                    1.0,
                    ACTIVE_BORDER,
                );
                let kx = sw.x + sw.w - 10.;
                let ky = sw.y + 10.;
                c.radial_glow(kx, ky, 11., 11., GLOW);
                c.circle(kx, ky, 6.5, FG);
            } else {
                c.rounded(sw, 10., if sw_hot { PILL_HOT } else { SWITCH_OFF });
                c.circle(sw.x + 10., sw.y + 10., 6.5, SWITCH_KNOB_OFF);
            }

            // Footer.
            c.line([(14., 339.), (WIDTH - 14., 339.)], 1.0, DIVIDER);
            let reset_hot = self.hover == Some(Reset);
            c.text_aligned(
                Rect {
                    x: 18.,
                    y: 342.,
                    w: 110.,
                    h: 22.,
                },
                "Reset defaults",
                11.5,
                500,
                if reset_hot { BRASS } else { HINT },
                DT_LEFT,
            );
            c.text_aligned(
                Rect {
                    x: 190.,
                    y: 342.,
                    w: 134.,
                    h: 22.,
                },
                "Saved locally",
                11.,
                400,
                FAINT,
                DT_RIGHT,
            );
        });
    }

    fn click(&mut self, hwnd: HWND, ctrl: Control) {
        use Control::*;
        let mut changed = true;
        match ctrl {
            Close => {
                self.done = true;
                return;
            }
            SeekDown => self.settings.step_seek(false),
            SeekUp => self.settings.step_seek(true),
            QuickDown => self.settings.step_quick_speed(false),
            QuickUp => self.settings.step_quick_speed(true),
            StepDown => self.settings.step_speed_increment(false),
            StepUp => self.settings.step_speed_increment(true),
            VolDown => self.settings.step_volume(false),
            VolUp => self.settings.step_volume(true),
            ModeFast => self.settings.export_mode = Mode::Fast,
            ModePrecise => self.settings.export_mode = Mode::Precise,
            FolderPick => {
                self.picking_folder = true;
                let picked = dialog::choose_folder(hwnd, "Choose default clip export folder");
                self.picking_folder = false;
                unsafe {
                    SetForegroundWindow(hwnd);
                }
                if let Some(dir) = picked {
                    self.settings.export_dir = Some(dir);
                } else {
                    changed = false;
                }
            }
            FolderClear => self.settings.export_dir = None,
            Hwdec => self.settings.hwdec = !self.settings.hwdec,
            Reset => self.settings = Settings::default(),
        }
        if changed {
            (self.on_change)(&self.settings);
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
        }
    }
}

unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PanelState<'_>;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, w, l);
        }
        let state = &mut *ptr;
        match msg {
            WM_ERASEBKGND => return 1,
            WM_PAINT => state.paint(hwnd),
            WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
                let icon = if state.hover.is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(null_mut(), icon));
                return 1;
            }
            WM_MOUSEMOVE => {
                let x = l as i16 as f32 / state.scale;
                let y = (l >> 16) as i16 as f32 / state.scale;
                let hit = state.hit(x, y);
                if hit != state.hover {
                    state.hover = hit;
                    InvalidateRect(hwnd, null(), 0);
                }
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                });
            }
            WM_MOUSELEAVE => {
                if state.hover.take().is_some() {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            WM_LBUTTONDOWN => {
                let x = l as i16 as f32 / state.scale;
                let y = (l >> 16) as i16 as f32 / state.scale;
                if let Some(ctrl) = state.hit(x, y) {
                    state.click(hwnd, ctrl);
                }
            }
            WM_KEYDOWN if w as u16 == VK_ESCAPE => state.done = true,
            WM_ACTIVATE if (w & 0xffff) as u32 == WA_INACTIVE && !state.picking_folder => {
                state.done = true;
            }
            WM_CANCELMODE | WM_KILLFOCUS if !state.picking_folder => state.done = true,
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}

fn ensure_panel_class() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(panel_proc),
            hInstance: instance,
            lpszClassName: w!("Kite.SettingsPanel"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&class) != 0
    })
}

pub fn show(
    hwnd: HWND,
    initial: Settings,
    anchor: Option<Rect>,
    on_change: &mut dyn FnMut(&Settings),
) {
    if !ensure_panel_class() {
        return;
    }
    let scale = window::scale(hwnd);
    let pw = (WIDTH * scale).round() as i32;
    let ph = (HEIGHT * scale).round() as i32;

    unsafe {
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client);
        let (mut x, mut y, ref_pt) = if let Some(rect) = anchor {
            let mut right_edge = POINT {
                x: ((rect.x + rect.w) * scale).round() as i32,
                y: (rect.y * scale).round() as i32,
            };
            ClientToScreen(hwnd, &mut right_edge);
            let gap = (24. * scale).round() as i32;
            (right_edge.x - pw, right_edge.y - gap - ph, right_edge)
        } else {
            let mut center = POINT {
                x: client.right / 2,
                y: client.bottom / 2,
            };
            ClientToScreen(hwnd, &mut center);
            (center.x - pw / 2, center.y - ph / 2, center)
        };

        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromPoint(ref_pt, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let margin = (8. * scale).round() as i32;
            let work = info.rcWork;
            x = x.clamp(
                work.left + margin,
                (work.right - margin - pw).max(work.left + margin),
            );
            y = y.clamp(
                work.top + margin,
                (work.bottom - margin - ph).max(work.top + margin),
            );
        }

        let instance = GetModuleHandleW(null());
        let panel = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("Kite.SettingsPanel"),
            null(),
            WS_POPUP | WS_CLIPSIBLINGS,
            x,
            y,
            pw,
            ph,
            hwnd,
            null_mut(),
            instance,
            null(),
        );
        if panel.is_null() {
            return;
        }

        let dark: i32 = 1;
        DwmSetWindowAttribute(
            panel,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            4,
        );
        let corner = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            panel,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            4,
        );
        let border: u32 = 0x0024344c; // RGB(0x4c, 0x34, 0x24)
        DwmSetWindowAttribute(
            panel,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const u32).cast(),
            4,
        );

        let mut state = PanelState {
            settings: initial,
            hover: None,
            done: false,
            picking_folder: false,
            scale,
            on_change,
        };
        SetWindowLongPtrW(
            panel,
            GWLP_USERDATA,
            (&mut state as *mut PanelState<'_>) as isize,
        );
        ShowWindow(panel, SW_SHOW);
        UpdateWindow(panel);

        let mut msg = MSG::default();
        while !state.done {
            let status = GetMessageW(&mut msg, null_mut(), 0, 0);
            if status <= 0 {
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if msg.hwnd == hwnd && msg.message == WM_CLOSE {
                state.done = true;
                PostMessageW(hwnd, WM_CLOSE, msg.wParam, msg.lParam);
                break;
            }
            if msg.hwnd == hwnd && msg.message == WM_TIMER && msg.wParam == 2 {
                continue;
            }
            if !state.picking_folder
                && msg.hwnd != panel
                && matches!(
                    msg.message,
                    WM_LBUTTONDOWN
                        | WM_RBUTTONDOWN
                        | WM_MBUTTONDOWN
                        | WM_NCLBUTTONDOWN
                        | WM_NCRBUTTONDOWN
                )
            {
                state.done = true;
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(panel, GWLP_USERDATA, 0);
        DestroyWindow(panel);
        PostMessageW(hwnd, kite::player::WAKE, 0, 0);
    }
}
