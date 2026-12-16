use crate::canvas::Canvas;
use kite::{
    export::Mode as ExportMode,
    timeline::{Edge, clock},
    ui::{Action::*, Layout, Rect, View},
};
use windows_sys::Win32::Foundation::HWND;

const BG: u32 = 0xff14171d;
const INK: u32 = 0xff0d2222;
const WHITE: u32 = 0xfff3f6fa;
const MUTED: u32 = 0xffa3adbc;
const FAINT: u32 = 0xff434b58;
const MINT: u32 = 0xff60e8ca;
const LIGHT: u32 = 0xff99f5de;
const PANEL: u32 = 0xff232831;
const HOT: u32 = 0xff303741;

pub fn draw(hwnd: HWND, v: &View, p: &Layout, s: f32) {
    Canvas::paint(hwnd, p.width, p.height, p.top, s, BG, |c, dirty_height| {
        if v.playing_file {
            transport(c, v, p, dirty_height);
        } else {
            welcome(c, v, p);
        }
    });
}

fn folder(c: &Canvas, x: f32, y: f32, color: u32) {
    c.line(
        [
            (x - 9., y + 7.),
            (x - 9., y - 7.),
            (x - 3., y - 7.),
            (x, y - 4.),
            (x + 7., y - 4.),
            (x + 7., y - 1.),
        ],
        1.6,
        color,
    );
    c.line(
        [
            (x - 9., y + 7.),
            (x - 6., y - 1.),
            (x + 10., y - 1.),
            (x + 7., y + 7.),
            (x - 9., y + 7.),
        ],
        1.6,
        color,
    );
}

fn welcome(c: &mut Canvas, v: &View, p: &Layout) {
    let (x, y) = (p.width / 2., p.height / 2.);
    // Folded play symbol.
    let k = y - 56.;
    c.polygon([(x - 27., k - 30.), (x + 32., k), (x - 8., k)], MINT);
    c.polygon([(x - 8., k), (x + 32., k), (x - 27., k + 30.)], 0xff27b69f);
    c.polygon(
        [
            (x - 27., k - 30.),
            (x - 8., k),
            (x - 27., k + 30.),
            (x - 20., k),
        ],
        LIGHT,
    );
    let r = p.buttons[0].1;
    c.rounded(r, 10., if v.hover == Some(Open) { LIGHT } else { MINT });
    folder(c, x - 53., y + 34., INK);
    c.text(
        Rect::centered(x + 15., y + 34., 120., 38.),
        "Open video",
        16.,
        600,
        INK,
    );
    c.text(
        Rect::centered(x, y + 82., p.width - 40., 24.),
        v.notice
            .as_deref()
            .unwrap_or("Drop a file here  ·  Ctrl + O"),
        14.,
        400,
        MUTED,
    );
}

fn chevron(c: &Canvas, x: f32, y: f32) {
    c.line(
        [(x - 4., y - 2.), (x, y + 2.), (x + 4., y - 2.)],
        1.6,
        MUTED,
    );
}

fn transport(c: &mut Canvas, v: &View, p: &Layout, dirty_height: f32) {
    let w = p.width;
    let row = p.top + 54.;
    let time = v.time;
    let rail = p.track;
    let y = rail.center().1;
    let at = |t| rail.x + rail.w * time.fraction(t) as f32;
    let play = at(time.position());
    c.line([(rail.x, y), (rail.x + rail.w, y)], 4., FAINT);
    if v.trim {
        c.line([(at(time.start()), y), (at(time.end()), y)], 5., MINT);
    } else {
        c.line([(rail.x, y), (play, y)], 4., MINT);
    }
    c.circle(play, y, if v.hover == Some(Seek) { 7. } else { 5.5 }, WHITE);
    for &(a, r) in &p.buttons {
        if let Handle(_) = a {
            let (x, y) = r.center();
            let color = if v.hover == Some(a) { LIGHT } else { MINT };
            c.rounded(Rect::centered(x, y, 10., 24.), 3., color);
            c.line([(x, y - 4.), (x, y + 4.)], 1.6, INK);
        }
    }
    // During normal playback only the rail moves between clock ticks.
    if dirty_height <= 32. {
        return;
    }
    c.line([(56., row - 9.), (56., row + 9.)], 1., FAINT);
    let time_width = if time.duration() >= 3600. { 170. } else { 120. };
    c.text(
        Rect::centered(207. + time_width / 2., row, time_width, 28.),
        format!(
            "{}   /   {}",
            clock(time.position(), false),
            clock(time.duration(), false)
        ),
        14.,
        500,
        WHITE,
    );
    if let Some(note) = &v.notice {
        let left = 215. + time_width;
        let width = w - 330. - left;
        if width > 40. {
            c.text(
                Rect::centered(left + width / 2., row, width, 28.),
                note,
                13.,
                400,
                MINT,
            );
        }
    }
    if v.trim {
        c.line([(20., p.top + 85.), (w - 20., p.top + 85.)], 1., PANEL);
        let hint = if v.mode == ExportMode::Fast {
            "Fast copy can start at an earlier keyframe"
        } else {
            "Precise re-encodes to MP4"
        };
        let label = format!(
            "{} selected    ·    {hint}",
            clock(time.end() - time.start(), true)
        );
        c.text(
            Rect::centered(w / 2., p.top + 146., w - 30., 22.),
            label,
            12.,
            400,
            MUTED,
        );
    }
    for &(a, r) in &p.buttons {
        let (x, y) = r.center();
        let hot = v.hover == Some(a);
        let accent = if hot { LIGHT } else { MINT };
        let color = if hot { WHITE } else { 0xffd4dbe4 };
        let active = v.trim && a == Trim;
        if active {
            c.rounded(r, 8., 0xff1e403d);
        } else if hot && !matches!(a, Play | Volume | Seek | Handle(_) | Export) {
            c.rounded(r, 8., HOT);
        } else if matches!(a, Mark(_) | Mode | Trim) {
            c.rounded(r, 8., PANEL);
        }
        match a {
            Open => folder(c, x, y, color),
            Play => {
                c.circle(x, y, 21., accent);
                if v.paused || v.ended {
                    c.polygon([(x - 5., y - 9.), (x + 10., y), (x - 5., y + 9.)], INK);
                } else {
                    for dx in [-4., 4.] {
                        c.rounded(Rect::centered(x + dx, y, 4., 16.), 1.3, INK);
                    }
                }
            }
            Back | Forward => {
                let dir = if a == Back { -1. } else { 1. };
                c.arc((x, y + 1.), 9., (-90. - dir * 12., -dir * 305.), 1.6, color);
                c.line(
                    [(x, y - 12.), (x + dir * 4., y - 8.), (x, y - 5.)],
                    1.6,
                    color,
                );
                c.text(Rect::centered(x, y + 1., 14., 15.), "5", 10., 600, color);
            }
            Mute => {
                c.line(
                    [
                        (x - 9., y - 3.),
                        (x - 5., y - 3.),
                        (x, y - 7.),
                        (x, y + 7.),
                        (x - 5., y + 3.),
                        (x - 9., y + 3.),
                        (x - 9., y - 3.),
                    ],
                    1.6,
                    color,
                );
                if v.muted || v.volume < 0.5 {
                    for i in [-3., 3.] {
                        c.line([(x + 4., y + i), (x + 10., y - i)], 1.6, color);
                    }
                } else {
                    c.arc((x, y), 5., (-38., 76.), 1.6, color);
                    if v.volume > 45. {
                        c.arc((x, y), 9., (-41., 82.), 1.6, color);
                    }
                }
            }
            Volume => {
                let end = if v.muted {
                    r.x
                } else {
                    r.x + r.w * v.volume as f32 / 100.
                };
                c.line([(r.x, y), (r.x + r.w, y)], 3., FAINT);
                c.line([(r.x, y), (end, y)], 3., color);
                c.circle(end, y, if hot { 5. } else { 4. }, WHITE);
            }
            Rate => {
                c.text(
                    Rect::centered(x - 7., y, 48., 26.),
                    format!("{}×", v.speed),
                    14.,
                    600,
                    WHITE,
                );
                chevron(c, x + 20., y + 1.);
            }
            Trim => {
                let col = if active { MINT } else { color };
                for d in [-1., 1.] {
                    c.arc((x - 22., y + 5. * d), 3., (0., 360.), 1.5, col);
                    c.line([(x - 19.5, y + 3.5 * d), (x - 9., y - 7. * d)], 1.5, col);
                }
                c.text(Rect::centered(x + 11., y, 50., 28.), "Trim", 14., 600, col);
            }
            Fullscreen => {
                for i in [-1., 1.] {
                    for j in [-1., 1.] {
                        let (d, e) = if v.fullscreen { (3., 8.) } else { (8., 3.) };
                        c.line(
                            [
                                (x + i * e, y + j * d),
                                (x + i * d, y + j * d),
                                (x + i * d, y + j * e),
                            ],
                            1.7,
                            color,
                        );
                    }
                }
            }
            Mark(edge) => {
                let (key, t) = if edge == Edge::In {
                    ("In", time.start())
                } else {
                    ("Out", time.end())
                };
                c.text(r, format!("{key}   {}", clock(t, true)), 13., 600, WHITE);
            }
            Clear => c.text(r, "Reset", 13., 500, MUTED),
            Mode => {
                c.text(
                    Rect::centered(x - 8., y, 88., 28.),
                    if v.mode == ExportMode::Fast {
                        "Fast copy"
                    } else {
                        "Precise"
                    },
                    14.,
                    500,
                    WHITE,
                );
                chevron(c, x + 39., y + 1.);
            }
            Export => {
                c.rounded(r, 8., if v.exporting { MUTED } else { accent });
                c.text(
                    r,
                    if v.exporting {
                        "Exporting…"
                    } else {
                        "Export clip"
                    },
                    14.,
                    600,
                    INK,
                );
            }
            _ => (),
        }
    }
}
