//! Double-buffer the control strip only. GDI+ draws the vector shapes, then
//! GDI draws ClearType labels in one pass before the buffer is presented.
use kite::ui::Rect;
use std::ptr::null_mut;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
    },
    core::w,
};

pub struct Graphics(usize);

impl Graphics {
    pub fn start() -> Option<Self> {
        let mut token = 0;
        let info = GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..Default::default()
        };
        (unsafe { GdiplusStartup(&mut token, &info, null_mut()) } == 0).then_some(Self(token))
    }
}
impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe {
            GdiplusShutdown(self.0);
        }
    }
}

pub struct Canvas {
    g: *mut GpGraphics,
    labels: Vec<(Rect, String, f32, i32, u32)>,
}

impl Canvas {
    pub fn paint(
        hwnd: HWND,
        width: f32,
        height: f32,
        top: f32,
        s: f32,
        background: u32,
        draw: impl FnOnce(&mut Self, f32),
    ) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let screen = BeginPaint(hwnd, &mut ps);
            let y = (top * s).round() as i32;
            let h = ((height * s).round() as i32).min(ps.rcPaint.bottom) - y;
            let w = (width * s).round() as i32;
            if h > 0 && w > 0 {
                let dc = CreateCompatibleDC(screen);
                let bmp = CreateCompatibleBitmap(screen, w, h);
                let old = SelectObject(dc, bmp);
                let mut g = null_mut();
                if GdipCreateFromHDC(dc, &mut g) == 0 {
                    GdipGraphicsClear(g, background);
                    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                    GdipScaleWorldTransform(g, s, s, MatrixOrderPrepend);
                    GdipTranslateWorldTransform(g, 0., -top, MatrixOrderPrepend);
                    let mut canvas = Canvas {
                        g,
                        labels: Vec::new(),
                    };
                    draw(&mut canvas, h as f32 / s);
                    GdipDeleteGraphics(g);
                    SetBkMode(dc, TRANSPARENT as i32);
                    for (r, label, size, weight, color) in canvas.labels {
                        let font = CreateFontW(
                            -(size * s).round() as i32,
                            0,
                            0,
                            0,
                            weight,
                            0,
                            0,
                            0,
                            DEFAULT_CHARSET as u32,
                            0,
                            0,
                            CLEARTYPE_QUALITY as u32,
                            0,
                            w!("Segoe UI"),
                        );
                        let old_font = SelectObject(dc, font);
                        SetTextColor(dc, color.swap_bytes() >> 8);
                        let text: Vec<_> = label.encode_utf16().collect();
                        let mut rect = RECT {
                            left: (r.x * s).round() as i32,
                            top: (r.y * s).round() as i32 - y,
                            right: ((r.x + r.w) * s).round() as i32,
                            bottom: ((r.y + r.h) * s).round() as i32 - y,
                        };
                        DrawTextW(
                            dc,
                            text.as_ptr(),
                            text.len() as i32,
                            &mut rect,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                        );
                        SelectObject(dc, old_font);
                        DeleteObject(font);
                    }
                    BitBlt(screen, 0, y, w, h, dc, 0, 0, SRCCOPY);
                }
                SelectObject(dc, old);
                DeleteObject(bmp);
                DeleteDC(dc);
            }
            EndPaint(hwnd, &ps);
        }
    }

    pub fn text(&mut self, r: Rect, label: impl Into<String>, size: f32, weight: i32, color: u32) {
        self.labels.push((r, label.into(), size, weight, color));
    }

    fn brush(&self, color: u32, draw: impl FnOnce(*mut GpBrush)) {
        unsafe {
            let mut fill = null_mut();
            if GdipCreateSolidFill(color, &mut fill) == 0 {
                draw(fill.cast());
                GdipDeleteBrush(fill.cast());
            }
        }
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, color: u32) {
        self.brush(color, |b| unsafe {
            GdipFillEllipse(self.g, b, x - r, y - r, r * 2., r * 2.);
        });
    }

    pub fn rounded(&self, rect: Rect, r: f32, color: u32) {
        let Rect { x, y, w, h } = rect;
        let d = r * 2.;
        self.brush(color, |b| unsafe {
            let mut p = null_mut();
            GdipCreatePath(FillModeAlternate, &mut p);
            for (px, py, angle) in [
                (x, y, 180.),
                (x + w - d, y, 270.),
                (x + w - d, y + h - d, 0.),
                (x, y + h - d, 90.),
            ] {
                GdipAddPathArc(p, px, py, d, d, angle, 90.);
            }
            GdipClosePathFigure(p);
            GdipFillPath(self.g, b, p);
            GdipDeletePath(p);
        });
    }

    pub fn polygon<const N: usize>(&self, points: [(f32, f32); N], color: u32) {
        let pts = points.map(|(x, y)| PointF { X: x, Y: y });
        self.brush(color, |b| unsafe {
            GdipFillPolygon(self.g, b, pts.as_ptr(), N as i32, FillModeAlternate);
        });
    }

    fn pen(&self, color: u32, width: f32, draw: impl FnOnce(*mut GpPen)) {
        unsafe {
            let mut p = null_mut();
            if GdipCreatePen1(color, width, UnitPixel, &mut p) == 0 {
                GdipSetPenLineCap197819(p, LineCapRound, LineCapRound, DashCapRound);
                GdipSetPenLineJoin(p, LineJoinRound);
                draw(p);
                GdipDeletePen(p);
            }
        }
    }

    pub fn line<const N: usize>(&self, points: [(f32, f32); N], width: f32, color: u32) {
        let pts = points.map(|(x, y)| PointF { X: x, Y: y });
        self.pen(color, width, |p| unsafe {
            GdipDrawLines(self.g, p, pts.as_ptr(), N as i32);
        });
    }

    pub fn arc(&self, center: (f32, f32), r: f32, angles: (f32, f32), width: f32, color: u32) {
        let (x, y) = center;
        self.pen(color, width, |p| unsafe {
            GdipDrawArc(self.g, p, x - r, y - r, r * 2., r * 2., angles.0, angles.1);
        });
    }
}
