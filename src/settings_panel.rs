//! Compact, Sundial-styled floating settings panel with General and Shortcuts tabs.
use crate::{
    canvas::Canvas,
    dialog,
    popup::{self, BG, BRASS, FG},
    window,
};
use std::{
    path::Path,
    ptr::{null, null_mut},
};
use vane::{
    export::Mode,
    settings::{
        BindAction, Keybinds, SEEK_STEPS, SPEED_STEPS, Settings, VOLUME_STEPS, key_display,
    },
    timeline::format_speed,
    ui::Rect,
    update::{CURRENT_VERSION, UpdateKind, UpdateState, format_bytes},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const WIDTH: f32 = 342.;
const HEIGHT: f32 = 444.;
const UPDATE_TIMER_ID: usize = 1;
const RIGHT_X: f32 = 204.;
const RIGHT_W: f32 = 120.;
const CTRL_H: f32 = 24.;
const KEY_X: f32 = 236.;
const KEY_W: f32 = 88.;
const KEY_H: f32 = 21.;
const KEY_START_Y: f32 = 50.;
const KEY_PITCH: f32 = 25.;

const DIVIDER: u32 = 0x20ffd29a;

const LABEL: u32 = 0xfff0e4d4;
const SECTION: u32 = 0xffa88d73;
const HINT: u32 = 0xff9b846f;
const FAINT: u32 = 0xff7c6756;
const BRASS_HOT: u32 = 0xffffebb8;
const DISABLED: u32 = 0x55b39e8a;

const PILL_IDLE: u32 = 0x1affd29a;
const PILL_HOT: u32 = 0x32ffd29a;
const KEY_BORDER_IDLE: u32 = 0x28ffd29a;
const KEY_BORDER_HOT: u32 = 0x62ffd29a;
const RECORDING_BG: u32 = 0x3cff9d47;
const RECORDING_BORDER: u32 = 0xc8ffd29a;
const ACTIVE_BG: u32 = 0x30ff9d47;
const ACTIVE_BORDER: u32 = 0x70ffd29a;
const SWITCH_OFF: u32 = 0x22fff4d9;
const SWITCH_ON: u32 = 0x4cff9d47;
const SWITCH_ON_HOT: u32 = 0x62ff9d47;
const SWITCH_KNOB_OFF: u32 = 0xffc7b5a3;
const GLOW: u32 = 0x44ff9d47;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Shortcuts,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Control {
    Close,
    TabGeneral,
    TabShortcuts,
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
    Update,
    Bind(BindAction),
    Reset,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpdateCmd {
    Check,
    Install,
}

const STEPPER_CONTROLS: [(Control, Control); 4] = [
    (Control::SeekDown, Control::SeekUp),
    (Control::QuickDown, Control::QuickUp),
    (Control::StepDown, Control::StepUp),
    (Control::VolDown, Control::VolUp),
];

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

fn row_y(section_start: f32, index: usize) -> f32 {
    section_start + index as f32 * 33.
}

#[derive(Clone, Copy)]
struct StepperRects {
    minus: Rect,
    value: Rect,
    plus: Rect,
}

impl StepperRects {
    fn at(y: f32) -> Self {
        let top = y + (32. - CTRL_H) / 2.;
        Self {
            minus: rect(RIGHT_X, top, 24., CTRL_H),
            value: rect(RIGHT_X + 24., top, RIGHT_W - 48., CTRL_H),
            plus: rect(RIGHT_X + RIGHT_W - 24., top, 24., CTRL_H),
        }
    }
}

struct GeneralLayout {
    steppers: [StepperRects; 4],
    mode_track: Rect,
    mode_fast: Rect,
    mode_precise: Rect,
    folder_pick: Rect,
    folder_clear: Option<Rect>,
    hwdec: Rect,
    update_btn: Rect,
}

enum BodyLayout {
    General(GeneralLayout),
    Shortcuts([(BindAction, Rect); BindAction::ALL.len()]),
}

/// Single source of truth for settings panel control geometry, shared by
/// painting and hit-testing.
struct PanelLayout {
    close: Rect,
    tab_track: Rect,
    tab_general: Rect,
    tab_shortcuts: Rect,
    body: BodyLayout,
    reset: Rect,
}

impl PanelLayout {
    fn new(tab: Tab, has_export_dir: bool) -> Self {
        let tab_general = rect(126., 11., 72., 24.);
        let tab_shortcuts = rect(tab_general.x + tab_general.w, 11., 80., 24.);
        let tab_track = rect(tab_general.x, 11., tab_general.w + tab_shortcuts.w, 24.);
        let body = match tab {
            Tab::General => {
                let mode_top = row_y(242., 0) + (32. - CTRL_H) / 2.;
                let folder_top = row_y(242., 1) + (32. - CTRL_H) / 2.;
                let hw_top = row_y(242., 2) + (32. - 20.) / 2.;
                BodyLayout::General(GeneralLayout {
                    steppers: std::array::from_fn(|i| StepperRects::at(row_y(72., i))),
                    mode_track: rect(RIGHT_X, mode_top, RIGHT_W, CTRL_H),
                    mode_fast: rect(RIGHT_X, mode_top, RIGHT_W / 2., CTRL_H),
                    mode_precise: rect(RIGHT_X + RIGHT_W / 2., mode_top, RIGHT_W / 2., CTRL_H),
                    folder_pick: rect(
                        RIGHT_X,
                        folder_top,
                        if has_export_dir {
                            RIGHT_W - 26.
                        } else {
                            RIGHT_W
                        },
                        CTRL_H,
                    ),
                    folder_clear: has_export_dir
                        .then(|| rect(RIGHT_X + RIGHT_W - 22., folder_top, 22., CTRL_H)),
                    hwdec: rect(RIGHT_X + RIGHT_W - 38., hw_top, 38., 20.),
                    update_btn: rect(RIGHT_X + RIGHT_W - 86., 380., 86., CTRL_H),
                })
            }
            Tab::Shortcuts => BodyLayout::Shortcuts(std::array::from_fn(|i| {
                let y = KEY_START_Y + i as f32 * KEY_PITCH + (KEY_PITCH - KEY_H) / 2.;
                (BindAction::ALL[i], rect(KEY_X, y, KEY_W, KEY_H))
            })),
        };
        Self {
            close: Rect::centered(WIDTH - 22., 23., 24., 24.),
            tab_track,
            tab_general,
            tab_shortcuts,
            body,
            reset: rect(18., 416., 118., 22.),
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        for (ctrl, rect) in [
            (Close, self.close),
            (TabGeneral, self.tab_general),
            (TabShortcuts, self.tab_shortcuts),
            (Reset, self.reset),
        ] {
            if rect.contains(x, y) {
                return Some(ctrl);
            }
        }
        match &self.body {
            BodyLayout::General(g) => {
                for (stepper, (down, up)) in g.steppers.iter().zip(STEPPER_CONTROLS) {
                    if stepper.minus.contains(x, y) {
                        return Some(down);
                    }
                    if stepper.plus.contains(x, y) {
                        return Some(up);
                    }
                }
                for (ctrl, rect) in [
                    (ModeFast, g.mode_fast),
                    (ModePrecise, g.mode_precise),
                    (FolderPick, g.folder_pick),
                    (Hwdec, g.hwdec),
                    (Update, g.update_btn),
                ] {
                    if rect.contains(x, y) {
                        return Some(ctrl);
                    }
                }
                g.folder_clear
                    .filter(|r| r.contains(x, y))
                    .map(|_| FolderClear)
            }
            BodyLayout::Shortcuts(keys) => keys
                .iter()
                .find(|(_, r)| r.contains(x, y))
                .map(|(a, _)| Bind(*a)),
        }
    }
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
    tab: Tab,
    recording: Option<BindAction>,
    hover: Option<Control>,
    done: bool,
    picking_folder: bool,
    scale: f32,
    update_state: UpdateState,
    timer_active: bool,
    on_change: &'a mut dyn FnMut(&Settings),
    on_update: &'a mut dyn FnMut(Option<UpdateCmd>) -> (UpdateState, bool),
}

impl PanelState<'_> {
    fn layout(&self) -> PanelLayout {
        PanelLayout::new(self.tab, self.settings.export_dir.is_some())
    }

    fn hit(&self, x: f32, y: f32) -> Option<Control> {
        self.layout().hit(x, y)
    }

    fn draw_stepper(
        &self,
        c: &mut Canvas,
        rects: StepperRects,
        value: String,
        controls: (Control, Control),
        enabled: (bool, bool),
    ) {
        for (ctrl, rect, active, plus) in [
            (controls.0, rects.minus, enabled.0, false),
            (controls.1, rects.plus, enabled.1, true),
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
        c.text(rects.value, value, 13., 600, BRASS);
    }

    fn paint_general(&self, c: &mut Canvas, layout: &GeneralLayout) {
        use Control::*;
        let keys = self.settings.keys;
        c.text_aligned(
            Rect {
                x: 18.,
                y: 54.,
                w: 140.,
                h: 16.,
            },
            "PLAYBACK",
            10.,
            600,
            SECTION,
            DT_LEFT,
        );
        let seek_hint = format!(
            "{} / {}",
            key_display(keys.rewind),
            key_display(keys.forward)
        );
        let quick_hint = key_display(keys.quick_speed);
        let step_hint = format!(
            "{} / {}",
            key_display(keys.speed_down),
            key_display(keys.speed_up)
        );
        for (i, (label, hint)) in [
            ("Seek step", seek_hint.as_str()),
            ("Quick speed", quick_hint.as_str()),
            ("Speed step", step_hint.as_str()),
            ("Volume step", "↑ / ↓"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = row_y(72., i);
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
                    x: 120.,
                    y,
                    w: 72.,
                    h: 32.,
                },
                hint,
                11.5,
                500,
                HINT,
                DT_RIGHT,
            );
        }
        let steppers = [
            (
                format_seconds(self.settings.seek_step),
                (
                    self.settings.seek_step > SEEK_STEPS[0] + 0.001,
                    self.settings.seek_step < *SEEK_STEPS.last().unwrap() - 0.001,
                ),
            ),
            (
                format_speed(self.settings.quick_speed),
                (
                    self.settings.quick_speed > 0.26,
                    self.settings.quick_speed < 3.99,
                ),
            ),
            (
                format_speed(self.settings.speed_step),
                (
                    self.settings.speed_step > SPEED_STEPS[0] + 0.001,
                    self.settings.speed_step < *SPEED_STEPS.last().unwrap() - 0.001,
                ),
            ),
            (
                format!("{}%", self.settings.volume_step),
                (
                    self.settings.volume_step > VOLUME_STEPS[0],
                    self.settings.volume_step < *VOLUME_STEPS.last().unwrap(),
                ),
            ),
        ];
        for ((rects, controls), (value, enabled)) in layout
            .steppers
            .into_iter()
            .zip(STEPPER_CONTROLS)
            .zip(steppers)
        {
            self.draw_stepper(c, rects, value, controls, enabled);
        }

        c.line([(14., 214.), (WIDTH - 14., 214.)], 1.0, DIVIDER);

        c.text_aligned(
            Rect {
                x: 18.,
                y: 224.,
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
            let y = row_y(242., i);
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

        c.rounded(layout.mode_track, 6., PILL_IDLE);
        for (ctrl, mode, r, text) in [
            (ModeFast, Mode::Fast, layout.mode_fast, "Fast"),
            (ModePrecise, Mode::Precise, layout.mode_precise, "Precise"),
        ] {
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

        let has_dir = layout.folder_clear.is_some();
        let pick_r = layout.folder_pick;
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
        if let Some(clr) = layout.folder_clear {
            let clr_hot = self.hover == Some(FolderClear);
            c.rounded(clr, 5.5, if clr_hot { PILL_HOT } else { PILL_IDLE });
            let (x, y) = clr.center();
            let col = if clr_hot { BRASS_HOT } else { HINT };
            c.line([(x - 3.4, y - 3.4), (x + 3.4, y + 3.4)], 1.4, col);
            c.line([(x + 3.4, y - 3.4), (x - 3.4, y + 3.4)], 1.4, col);
        }

        let sw = layout.hwdec;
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

        c.line([(14., 350.), (WIDTH - 14., 350.)], 1.0, DIVIDER);
        c.text_aligned(
            Rect {
                x: 18.,
                y: 359.,
                w: 140.,
                h: 16.,
            },
            "UPDATES",
            10.,
            600,
            SECTION,
            DT_LEFT,
        );
        c.text_aligned(
            Rect {
                x: 18.,
                y: 375.,
                w: 204.,
                h: 18.,
            },
            format!("Version {CURRENT_VERSION}"),
            13.,
            500,
            LABEL,
            DT_LEFT,
        );
        let (sub_text, sub_col, btn_label, btn_enabled, btn_accent) = match &self.update_state {
            UpdateState::Idle => ("Checks on launch".into(), FAINT, "Check", true, false),
            UpdateState::Checking => ("Checking…".into(), HINT, "Checking…", false, false),
            UpdateState::UpToDate => ("Up to date".into(), HINT, "Check", true, false),
            UpdateState::Available(plan) => {
                let size = match plan.kind {
                    UpdateKind::ExeOnly => format_bytes(plan.size),
                    UpdateKind::FullZip => format!("Full {}", format_bytes(plan.size)),
                };
                (
                    format!("{} ready · {size}", plan.version),
                    BRASS,
                    "Update",
                    true,
                    true,
                )
            }
            UpdateState::Installing(plan) => (
                format!("Installing {}…", plan.version),
                BRASS,
                "Installing…",
                false,
                true,
            ),
            UpdateState::Failed(err) => {
                let short = if err.chars().count() > 36 {
                    let prefix: String = err.chars().take(35).collect();
                    format!("{prefix}…")
                } else {
                    err.clone()
                };
                (short, HINT, "Retry", true, false)
            }
        };
        c.text_aligned(
            Rect {
                x: 18.,
                y: 393.,
                w: 214.,
                h: 15.,
            },
            sub_text,
            11.,
            400,
            sub_col,
            DT_LEFT,
        );
        let ub = layout.update_btn;
        let ub_hot = btn_enabled && self.hover == Some(Update);
        if btn_accent {
            c.rounded(ub, 5.5, if ub_hot { RECORDING_BG } else { ACTIVE_BG });
            c.rounded_stroke(
                Rect {
                    x: ub.x + 0.5,
                    y: ub.y + 0.5,
                    w: ub.w - 1.,
                    h: ub.h - 1.,
                },
                5.5,
                1.0,
                if ub_hot {
                    RECORDING_BORDER
                } else {
                    ACTIVE_BORDER
                },
            );
        } else {
            c.rounded(ub, 5.5, if ub_hot { PILL_HOT } else { PILL_IDLE });
        }
        c.text(
            ub,
            btn_label,
            12.,
            if btn_accent { 600 } else { 500 },
            if !btn_enabled {
                DISABLED
            } else if ub_hot {
                BRASS_HOT
            } else if btn_accent {
                BRASS
            } else {
                FG
            },
        );
    }

    fn paint_shortcuts(&self, c: &mut Canvas, keycaps: &[(BindAction, Rect)]) {
        for (i, &(action, r)) in keycaps.iter().enumerate() {
            let y = KEY_START_Y + i as f32 * KEY_PITCH;
            c.text_aligned(
                Rect {
                    x: 18.,
                    y,
                    w: 206.,
                    h: KEY_PITCH,
                },
                action.label(),
                12.5,
                500,
                LABEL,
                DT_LEFT,
            );
            let rec = self.recording == Some(action);
            let hot = self.hover == Some(Control::Bind(action));
            let (bg, border, fg) = if rec {
                (RECORDING_BG, RECORDING_BORDER, BRASS_HOT)
            } else if hot {
                (PILL_HOT, KEY_BORDER_HOT, BRASS_HOT)
            } else {
                (PILL_IDLE, KEY_BORDER_IDLE, BRASS)
            };
            c.rounded(r, 5., bg);
            c.rounded_stroke(
                Rect {
                    x: r.x + 0.5,
                    y: r.y + 0.5,
                    w: r.w - 1.,
                    h: r.h - 1.,
                },
                5.,
                1.0,
                border,
            );
            let text = if rec {
                "Press key…".into()
            } else {
                key_display(self.settings.keys.get(action))
            };
            c.text(r, text, if rec { 11.5 } else { 12. }, 600, fg);
        }
    }

    fn paint(&self, hwnd: HWND) {
        use Control::*;
        let layout = self.layout();
        Canvas::paint(hwnd, WIDTH, HEIGHT, 0., self.scale, BG, |c| {
            popup::paint_surface(c, WIDTH, HEIGHT, 22.);

            // Header with segmented General / Shortcuts tabs.
            c.text_aligned(
                Rect {
                    x: 18.,
                    y: 10.,
                    w: 100.,
                    h: 26.,
                },
                "Settings",
                14.5,
                600,
                FG,
                DT_LEFT,
            );
            c.rounded(layout.tab_track, 6., PILL_IDLE);
            for (ctrl, tab, r, title) in [
                (TabGeneral, Tab::General, layout.tab_general, "General"),
                (
                    TabShortcuts,
                    Tab::Shortcuts,
                    layout.tab_shortcuts,
                    "Shortcuts",
                ),
            ] {
                let active = self.tab == tab;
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
                    title,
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

            let close_hot = self.hover == Some(Close);
            if close_hot {
                c.rounded(layout.close, 5., PILL_HOT);
            }
            let (cx, cy) = layout.close.center();
            let close_col = if close_hot { BRASS_HOT } else { HINT };
            c.line([(cx - 4.2, cy - 4.2), (cx + 4.2, cy + 4.2)], 1.5, close_col);
            c.line([(cx + 4.2, cy - 4.2), (cx - 4.2, cy + 4.2)], 1.5, close_col);
            c.line([(14., 44.), (WIDTH - 14., 44.)], 1.0, DIVIDER);

            match &layout.body {
                BodyLayout::General(g) => self.paint_general(c, g),
                BodyLayout::Shortcuts(keys) => self.paint_shortcuts(c, keys),
            }

            // Footer.
            c.line([(14., 413.), (WIDTH - 14., 413.)], 1.0, DIVIDER);
            let reset_hot = self.hover == Some(Reset);
            let reset_label = match self.tab {
                Tab::General => "Reset defaults",
                Tab::Shortcuts => "Reset shortcuts",
            };
            c.text_aligned(
                layout.reset,
                reset_label,
                11.5,
                500,
                if reset_hot { BRASS } else { HINT },
                DT_LEFT,
            );
            let (status, status_col) = if self.recording.is_some() {
                ("Esc cancels", BRASS)
            } else if self.tab == Tab::Shortcuts {
                ("Click a key to rebind", FAINT)
            } else {
                ("Saved locally", FAINT)
            };
            c.text_aligned(
                Rect {
                    x: 164.,
                    y: 416.,
                    w: 160.,
                    h: 22.,
                },
                status,
                11.,
                400,
                status_col,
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
            TabGeneral => {
                self.tab = Tab::General;
                self.recording = None;
                changed = false;
            }
            TabShortcuts => {
                self.tab = Tab::Shortcuts;
                self.recording = None;
                changed = false;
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
            Update => {
                let cmd = match self.update_state {
                    UpdateState::Available(_) => Some(UpdateCmd::Install),
                    UpdateState::Checking | UpdateState::Installing(_) => None,
                    _ => Some(UpdateCmd::Check),
                };
                if let Some(cmd) = cmd {
                    let (next, close) = (self.on_update)(Some(cmd));
                    self.update_state = next;
                    self.sync_update_timer(hwnd);
                    if close {
                        self.done = true;
                        return;
                    }
                }
                changed = false;
            }
            Bind(action) => {
                self.recording = if self.recording == Some(action) {
                    None
                } else {
                    Some(action)
                };
                changed = false;
            }
            Reset => match self.tab {
                Tab::General => {
                    let (volume, muted, window) = (
                        self.settings.volume,
                        self.settings.muted,
                        self.settings.window,
                    );
                    self.settings = Settings {
                        volume,
                        muted,
                        window,
                        keys: self.settings.keys,
                        ..Settings::default()
                    };
                }
                Tab::Shortcuts => {
                    self.settings.keys = Keybinds::default();
                    self.recording = None;
                }
            },
        }
        if changed {
            (self.on_change)(&self.settings);
        }
        unsafe {
            InvalidateRect(hwnd, null(), 0);
        }
    }
    fn sync_update_timer(&mut self, hwnd: HWND) {
        let busy = matches!(
            self.update_state,
            UpdateState::Checking | UpdateState::Installing(_)
        );
        unsafe {
            if busy && !self.timer_active {
                SetTimer(hwnd, UPDATE_TIMER_ID, 120, None);
                self.timer_active = true;
            } else if !busy && self.timer_active {
                KillTimer(hwnd, UPDATE_TIMER_ID);
                self.timer_active = false;
            }
        }
    }
}

impl popup::PopupHandler for PanelState<'_> {
    fn is_done(&self) -> bool {
        self.done
    }

    fn dismiss(&mut self) {
        self.done = true;
    }

    fn allow_outside_dismiss(&self) -> bool {
        !self.picking_folder
    }

    fn handle_message(&mut self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        unsafe {
            match msg {
                WM_PAINT => {
                    self.sync_update_timer(hwnd);
                    self.paint(hwnd);
                }
                WM_TIMER if w == UPDATE_TIMER_ID => {
                    let (next, close) = (self.on_update)(None);
                    let updated = next != self.update_state;
                    self.update_state = next;
                    self.sync_update_timer(hwnd);
                    if close {
                        self.done = true;
                    } else if updated {
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
                    let icon = if self.hover.is_some() {
                        IDC_HAND
                    } else {
                        IDC_ARROW
                    };
                    SetCursor(LoadCursorW(null_mut(), icon));
                    return Some(1);
                }
                WM_MOUSEMOVE => {
                    let x = l as i16 as f32 / self.scale;
                    let y = (l >> 16) as i16 as f32 / self.scale;
                    let hit = self.hit(x, y);
                    if hit != self.hover {
                        self.hover = hit;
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
                    if self.hover.take().is_some() {
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                WM_LBUTTONDOWN => {
                    let x = l as i16 as f32 / self.scale;
                    let y = (l >> 16) as i16 as f32 / self.scale;
                    if let Some(ctrl) = self.hit(x, y) {
                        self.click(hwnd, ctrl);
                    } else if self.recording.take().is_some() {
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let vk = w as u16;
                    if let Some(action) = self.recording {
                        if vk == VK_ESCAPE {
                            self.recording = None;
                            InvalidateRect(hwnd, null(), 0);
                        } else if self.settings.keys.rebind(action, vk) {
                            self.recording = None;
                            (self.on_change)(&self.settings);
                            InvalidateRect(hwnd, null(), 0);
                        }
                        return Some(0);
                    }
                    if vk == VK_ESCAPE {
                        self.done = true;
                    }
                }
                _ => return None,
            }
            Some(0)
        }
    }
}

pub fn show(
    hwnd: HWND,
    initial: Settings,
    initial_update: UpdateState,
    anchor: Option<Rect>,
    on_change: &mut dyn FnMut(&Settings),
    on_update: &mut dyn FnMut(Option<UpdateCmd>) -> (UpdateState, bool),
) {
    let scale = window::scale(hwnd);
    let pw = (WIDTH * scale).round() as i32;
    let ph = (HEIGHT * scale).round() as i32;

    let (x, y, ref_pt) = unsafe {
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client);
        if let Some(rect) = anchor {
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
        }
    };
    let margin = (8. * scale).round() as i32;
    let pos = popup::clamp_to_monitor((x, y), (pw, ph), ref_pt, margin, false);

    let mut state = PanelState {
        settings: initial,
        tab: Tab::General,
        recording: None,
        hover: None,
        done: false,
        picking_folder: false,
        scale,
        update_state: initial_update,
        timer_active: false,
        on_change,
        on_update,
    };
    popup::run(hwnd, pos, (pw, ph), &mut state);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_in_bounds(r: Rect) {
        assert!(r.x >= 0. && r.y >= 0., "rect out of lower bounds: {r:?}");
        assert!(r.w > 0. && r.h > 0., "rect non-positive size: {r:?}");
        assert!(
            r.x + r.w <= WIDTH && r.y + r.h <= HEIGHT,
            "rect out of upper bounds ({WIDTH}x{HEIGHT}): {r:?}"
        );
    }

    fn assert_hit_center(layout: &PanelLayout, r: Rect, expected: Control) {
        assert_in_bounds(r);
        let (x, y) = r.center();
        assert_eq!(layout.hit(x, y), Some(expected));
    }

    #[test]
    fn general_tab_controls_hit_test_and_stay_in_bounds() {
        for has_export_dir in [false, true] {
            let layout = PanelLayout::new(Tab::General, has_export_dir);
            assert_in_bounds(layout.tab_track);
            assert_hit_center(&layout, layout.close, Control::Close);
            assert_hit_center(&layout, layout.tab_general, Control::TabGeneral);
            assert_hit_center(&layout, layout.tab_shortcuts, Control::TabShortcuts);
            assert_hit_center(&layout, layout.reset, Control::Reset);

            let BodyLayout::General(g) = &layout.body else {
                panic!("expected General body layout");
            };
            for (stepper, (down, up)) in g.steppers.iter().zip(STEPPER_CONTROLS) {
                assert_hit_center(&layout, stepper.minus, down);
                assert_in_bounds(stepper.value);
                let (vx, vy) = stepper.value.center();
                assert_eq!(layout.hit(vx, vy), None);
                assert_hit_center(&layout, stepper.plus, up);
            }
            assert_in_bounds(g.mode_track);
            assert_hit_center(&layout, g.mode_fast, Control::ModeFast);
            assert_hit_center(&layout, g.mode_precise, Control::ModePrecise);
            assert_hit_center(&layout, g.folder_pick, Control::FolderPick);
            assert_hit_center(&layout, g.hwdec, Control::Hwdec);
            assert_hit_center(&layout, g.update_btn, Control::Update);

            assert_eq!(g.folder_clear.is_some(), has_export_dir);
            if let Some(clear) = g.folder_clear {
                assert_hit_center(&layout, clear, Control::FolderClear);
            }
        }
    }

    #[test]
    fn shortcuts_tab_controls_hit_test_and_stay_in_bounds() {
        let layout = PanelLayout::new(Tab::Shortcuts, false);
        assert_in_bounds(layout.tab_track);
        assert_hit_center(&layout, layout.close, Control::Close);
        assert_hit_center(&layout, layout.tab_general, Control::TabGeneral);
        assert_hit_center(&layout, layout.tab_shortcuts, Control::TabShortcuts);
        assert_hit_center(&layout, layout.reset, Control::Reset);

        let BodyLayout::Shortcuts(keys) = &layout.body else {
            panic!("expected Shortcuts body layout");
        };
        assert_eq!(keys.len(), BindAction::ALL.len());
        for (&(action, rect), expected) in keys.iter().zip(BindAction::ALL) {
            assert_eq!(action, expected);
            assert_hit_center(&layout, rect, Control::Bind(expected));
        }
    }
}
