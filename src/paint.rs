//! Sundial S1 styling on the L1 Inline single-row layout.
use crate::canvas::Canvas;
use vane::{
    timeline::{Edge, clock, format_speed, format_trim_summary},
    ui::{Action::*, Layout, Rect, View},
};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{DT_LEFT, DT_RIGHT},
};

// Sundial palette (matched to Codex round-02 S1 Sundial).
const BG_FALLBACK: u32 = 0xff19100c;
const INK: u32 = 0xff22130b;
const FG: u32 = 0xfffff7e8;
const FG_SOFT: u32 = 0xd8fff2dc;
const EXPORT_FG: u32 = 0xfffff9ee;
const MUTED: u32 = 0xffb39e8a;
const EXPORTING: u32 = 0xff9a8572;
const BRASS: u32 = 0xffffd29a;
const BRASS_HOT: u32 = 0xffffebb8;
const PLAYHEAD_RIM: u32 = 0xff744127;
const GLINT: u32 = 0xffffffff;
const TRACK_IDLE: u32 = 0x68fff4d9;
const AMBER_GLOW_RGB: u32 = 0x00ff9d47;
const PLAYHEAD_GLOW: u32 = 0xb8ffdd9b;
const PLAYHEAD_GLOW_HOT: u32 = 0xdcffdd9b;
const HOVER_GLOW: u32 = 0x3cffdd9b;
const TRIM_ACTIVE_GLOW: u32 = 0x36ff9d47;

const SILK_BAR: [(f32, u32); 3] = [(0.0, 0xff24170f), (0.5, 0xff230f16), (1.0, 0xff391c0f)];
const SILK_WELCOME: [(f32, u32); 3] = [(0.0, 0xff160e0a), (0.5, 0xff180b10), (1.0, 0xff23120a)];
const DUSK_SEAM: [(f32, u32); 3] = [(0.0, 0xd80b0706), (0.45, 0x58120b09), (1.0, 0x00120b09)];
const GOLD_LEAF: [(f32, u32); 5] = [
    (0.0, 0xffffae7d),
    (0.25, 0xffffe297),
    (0.5, 0xfffffbdc),
    (0.75, 0xffefd29c),
    (1.0, 0xffffac88),
];
const CTA_GOLD: [(f32, u32); 3] = [(0.0, 0xfff0b878), (0.5, 0xffffdca0), (1.0, 0xffebb070)];
const CTA_GOLD_HOT: [(f32, u32); 3] = [(0.0, 0xffffcb8d), (0.5, 0xffffecc0), (1.0, 0xffffc484)];

pub fn draw(hwnd: HWND, v: &View, p: &Layout, s: f32) {
    Canvas::paint(hwnd, p.width, p.height, p.top, s, BG_FALLBACK, |c| {
        if v.playing_file {
            transport(c, v, p);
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

fn sliders_icon(c: &Canvas, x: f32, y: f32, color: u32) {
    // Minimalist two-rail Sundial sliders glyph matching scissors/export stroke weight.
    let w = 1.65;
    // Top rail with left-of-center ring.
    c.line([(x - 8.2, y - 4.2), (x - 4.6, y - 4.2)], w, color);
    c.circle_stroke(x - 2.3, y - 4.2, 2.3, w, color);
    c.line([(x + 0.1, y - 4.2), (x + 8.2, y - 4.2)], w, color);
    // Bottom rail with right-of-center ring.
    c.line([(x - 8.2, y + 4.2), (x - 0.1, y + 4.2)], w, color);
    c.circle_stroke(x + 2.3, y + 4.2, 2.3, w, color);
    c.line([(x + 4.6, y + 4.2), (x + 8.2, y + 4.2)], w, color);
}

fn welcome(c: &mut Canvas, v: &View, p: &Layout) {
    c.gradient_rect(
        Rect {
            x: 0.,
            y: 0.,
            w: p.width,
            h: p.height,
        },
        false,
        &SILK_WELCOME,
    );
    let (x, y) = (p.width / 2., p.height / 2.);
    let k = y - 62.;

    // Subtle sundial ambient warmth behind the Vane gnomon emblem.
    c.radial_glow(x, k, 130., 96., 0x2cff9d47);
    c.radial_glow(x + 6., k, 54., 46., 0x38ffdd9b);

    // Sculpted Vane brass gnomon rising off a luminous horizon line.
    let u = 0.72;
    c.line(
        [(x - 38. * u, k + 24. * u), (x + 38. * u, k + 24. * u)],
        3.2,
        BRASS,
    );
    c.polygon_soft(
        [
            (x - 22. * u, k + 22. * u),
            (x + 34. * u, k - 27. * u),
            (x + 2. * u, k + 22. * u),
        ],
        1.2,
        0xfffff4cf,
    );
    c.polygon_soft(
        [
            (x + 2. * u, k + 22. * u),
            (x + 34. * u, k - 27. * u),
            (x + 22. * u, k + 22. * u),
        ],
        1.2,
        0xffd9894f,
    );
    c.line(
        [(x - 20. * u, k + 20. * u), (x + 32. * u, k - 25. * u)],
        1.8,
        GLINT,
    );
    c.text(Rect::centered(x, y - 4., 160., 28.), "Vane", 20., 600, FG);

    let r = p.buttons[0].1;
    let hot = v.hover == Some(Open);
    if hot {
        c.radial_glow(r.center().0, r.center().1, 114., 38., 0x44ff9d47);
    }
    c.rounded_gradient(r, 22., if hot { &CTA_GOLD_HOT } else { &CTA_GOLD });
    folder(c, r.center().0 - 52., r.center().1, INK);
    c.text(
        Rect::centered(r.center().0 + 14., r.center().1, 120., 36.),
        "Open video",
        15.5,
        600,
        INK,
    );
    c.text(
        Rect::centered(x, y + 96., p.width - 40., 24.),
        v.notice
            .as_deref()
            .unwrap_or("Drop a file here  ·  Ctrl + O"),
        13.5,
        400,
        MUTED,
    );
    if let Some(&(_, sr)) = p.buttons.iter().find(|&&(a, _)| a == Settings) {
        let (sx, sy) = sr.center();
        let hot = v.hover == Some(Settings);
        if hot {
            c.radial_glow(sx, sy, 20., 20., HOVER_GLOW);
        }
        sliders_icon(c, sx, sy, if hot { BRASS } else { MUTED });
    }
}

fn draw_brass_stop(c: &Canvas, x: f32, y: f32, edge: Edge, hot: bool) {
    let k = if edge == Edge::In { 1. } else { -1. };
    let color = if hot { BRASS_HOT } else { BRASS };
    if hot {
        c.radial_glow(x, y, 16., 16., 0x58ffd29a);
    }
    // Curved brass end stop: '(' for In, ')' for Out, plus caliper tick.
    let angles = if edge == Edge::In {
        (115., 130.)
    } else {
        (-65., 130.)
    };
    c.arc(
        (x + 6.5 * k, y),
        10.,
        angles,
        if hot { 3.1 } else { 2.8 },
        color,
    );
    let (tx1, tx2) = if edge == Edge::In {
        (x - 4.2, x - 0.8)
    } else {
        (x + 0.8, x + 4.2)
    };
    c.line([(tx1, y), (tx2, y)], 2.0, color);
}

fn transport(c: &mut Canvas, v: &View, p: &Layout) {
    let w = p.width;
    let bar_h = p.height - p.top;
    let y = p.row;
    let time = v.time;
    let rail = p.track;

    // Seamless Sundial silk background with soft dusk melt along the top edge.
    c.gradient_rect(
        Rect {
            x: 0.,
            y: p.top,
            w,
            h: bar_h,
        },
        false,
        &SILK_BAR,
    );
    c.gradient_rect(
        Rect {
            x: 0.,
            y: p.top,
            w,
            h: 28.,
        },
        true,
        &DUSK_SEAM,
    );

    // Inline timeline scrubber.
    let at = |t| rail.x + rail.w * time.fraction(t) as f32;
    let play_x = at(time.position());
    let in_x = at(time.start());
    let out_x = at(time.end());

    // Translucent ivory hairline for the full duration.
    c.line([(rail.x, y), (rail.x + rail.w, y)], 1.8, TRACK_IDLE);

    // Glowing gold-leaf span: selected [In, Out] in trim mode, or elapsed [0, pos].
    let (span_a, span_b) = if v.trim {
        (in_x, out_x)
    } else {
        (rail.x, play_x)
    };
    c.band_glow(span_a, span_b, y, AMBER_GLOW_RGB, 1.0);
    c.gradient_line(span_a, span_b, y, 3.0, &GOLD_LEAF);

    // Curved brass end stops when trimming.
    if v.trim {
        draw_brass_stop(c, in_x, y, Edge::In, v.hover == Some(Handle(Edge::In)));
        draw_brass_stop(c, out_x, y, Edge::Out, v.hover == Some(Handle(Edge::Out)));
    }

    // Playhead dot with warm golden halo, fine bronze rim, and white glint.
    let seek_hot = v.hover == Some(Seek);
    c.radial_glow(
        play_x,
        y,
        if seek_hot { 18. } else { 15. },
        if seek_hot { 18. } else { 15. },
        if seek_hot {
            PLAYHEAD_GLOW_HOT
        } else {
            PLAYHEAD_GLOW
        },
    );
    let r = if seek_hot { 6.6 } else { 5.8 };
    c.circle(play_x, y, r, FG);
    c.circle_stroke(play_x, y, r, 1.1, PLAYHEAD_RIM);
    c.circle(play_x - 1.5, y - 1.4, 2.2, GLINT);

    // Elapsed / total duration readout.
    if time.duration() > 0. {
        let split = (p.clock.w - 12.) / 2.;
        let left = Rect {
            x: p.clock.x,
            y: p.clock.y,
            w: split,
            h: p.clock.h,
        };
        let right = Rect {
            x: p.clock.x + split,
            y: p.clock.y,
            w: p.clock.w - split,
            h: p.clock.h,
        };
        c.text_aligned(left, clock(time.position(), false), 13.5, 600, FG, DT_RIGHT);
        c.text_aligned(
            right,
            format!(" / {}", clock(time.duration(), false)),
            13.5,
            500,
            MUTED,
            DT_LEFT,
        );
    } else {
        c.text(p.clock, clock(time.position(), false), 14., 600, FG);
    }

    // Subtle contextual readout in the upper breathing space:
    // hovered trim handle > transient notice > active trim range summary.
    if let (true, Some(Handle(edge))) = (v.trim, v.hover) {
        let (hx, t) = if edge == Edge::In {
            (in_x, time.start())
        } else {
            (out_x, time.end())
        };
        let cx = hx.clamp(rail.x + 32., (rail.x + rail.w - 32.).max(rail.x + 32.));
        c.text(
            Rect::centered(cx, p.top + 12., 76., 18.),
            clock(t, true),
            11.5,
            600,
            BRASS,
        );
    } else if let Some(note) = &v.notice {
        c.text(
            Rect::centered(w / 2., p.top + 12., (w - 80.).max(60.), 18.),
            note,
            11.5,
            500,
            BRASS,
        );
    } else if v.trim && time.duration() > 0. {
        c.text(
            Rect::centered(w / 2., p.top + 12., (w - 80.).max(60.), 18.),
            format_trim_summary(time),
            11.5,
            500,
            MUTED,
        );
    }

    // Inline controls (Play, Speed, Trim, Export) — no boxy chrome.
    for &(action, rect) in &p.buttons {
        let (x, y) = rect.center();
        let hot = v.hover == Some(action);
        match action {
            Play => {
                if hot {
                    c.radial_glow(x, y, 20., 20., HOVER_GLOW);
                }
                let col = if hot { GLINT } else { FG };
                if v.paused || v.ended {
                    c.polygon_soft(
                        [(x - 5.8, y - 9.4), (x + 9.8, y), (x - 5.8, y + 9.4)],
                        1.6,
                        col,
                    );
                } else {
                    for dx in [-4.5, 4.5] {
                        c.rounded(Rect::centered(x + dx, y, 3.6, 17.5), 1.4, col);
                    }
                }
            }
            Rate => {
                if hot {
                    c.radial_glow(x, y, 26., 18., HOVER_GLOW);
                }
                c.text(
                    rect,
                    format_speed(v.speed),
                    15.5,
                    600,
                    if hot { BRASS } else { FG },
                );
            }
            Trim => {
                if v.trim {
                    c.radial_glow(x, y, 18., 18., TRIM_ACTIVE_GLOW);
                }
                if hot {
                    c.radial_glow(x, y, 20., 20., HOVER_GLOW);
                }
                let col = if hot {
                    BRASS_HOT
                } else if v.trim {
                    BRASS
                } else {
                    FG_SOFT
                };
                for k in [-1., 1.] {
                    c.circle_stroke(x - 6.0, y + 5.6 * k, 3.25, 1.7, col);
                    c.line([(x - 3.6, y + 3.5 * k), (x + 8.4, y - 7.7 * k)], 1.7, col);
                }
                if v.trim {
                    c.circle(x, y + 16., 1.8, BRASS);
                }
            }
            Export => {
                if hot {
                    c.radial_glow(x, y, 20., 20., HOVER_GLOW);
                }
                let col = if v.exporting {
                    EXPORTING
                } else if hot {
                    BRASS
                } else {
                    EXPORT_FG
                };
                c.line(
                    [
                        (x - 8.8, y + 2.2),
                        (x - 8.8, y + 7.7),
                        (x + 8.8, y + 7.7),
                        (x + 8.8, y + 2.2),
                    ],
                    1.75,
                    col,
                );
                c.line([(x, y + 2.2), (x, y - 9.9)], 1.75, col);
                c.line(
                    [(x - 5.0, y - 4.8), (x, y - 9.9), (x + 5.0, y - 4.8)],
                    1.75,
                    col,
                );
                if v.exporting {
                    let bar_w = 20.;
                    let bar_y = y + 16.;
                    let bar_x = x - bar_w / 2.;
                    c.line([(bar_x, bar_y), (bar_x + bar_w, bar_y)], 2.0, TRACK_IDLE);
                    let fill_w = bar_w * (v.export_progress.unwrap_or(0) as f32 / 100.0);
                    if fill_w > 0.25 {
                        c.line([(bar_x, bar_y), (bar_x + fill_w, bar_y)], 2.0, BRASS);
                    }
                }
            }
            Settings => {
                if hot {
                    c.radial_glow(x, y, 20., 20., HOVER_GLOW);
                }
                sliders_icon(c, x, y, if hot { BRASS } else { FG_SOFT });
            }
            _ => (),
        }
    }
}
