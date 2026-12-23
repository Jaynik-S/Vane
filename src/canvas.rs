//! Double-buffer the control strip only. GDI+ draws the vector shapes, then
//! GDI draws ClearType labels in one pass before the buffer is presented.
use std::{cell::RefCell, collections::HashMap, ptr::null_mut};
use vane::ui::Rect;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
    },
    core::w,
};

const MAX_CACHED_FONTS: usize = 64;

struct FontCache(HashMap<(i32, i32), HFONT>);

impl FontCache {
    fn clear(&mut self) {
        for (_, font) in self.0.drain() {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}

impl Drop for FontCache {
    fn drop(&mut self) {
        self.clear();
    }
}

thread_local! {
    static FONTS: RefCell<FontCache> = RefCell::new(FontCache(HashMap::new()));
}

fn cached_font(height_px: i32, weight: i32) -> HFONT {
    FONTS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let key = (height_px, weight);
        if let Some(&font) = cache.0.get(&key) {
            return font;
        }
        let font = unsafe {
            CreateFontW(
                height_px,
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
            )
        };
        if !font.is_null() {
            if cache.0.len() >= MAX_CACHED_FONTS {
                cache.clear();
            }
            cache.0.insert(key, font);
        }
        font
    })
}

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
    labels: Vec<(Rect, String, f32, i32, u32, u32)>,
}

impl Canvas {
    pub fn paint(
        hwnd: HWND,
        width: f32,
        height: f32,
        top: f32,
        s: f32,
        background: u32,
        draw: impl FnOnce(&mut Self),
    ) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let screen = BeginPaint(hwnd, &mut ps);
            let clip_left = ps.rcPaint.left.max(0);
            let clip_top = ps.rcPaint.top.max((top * s).floor() as i32);
            let clip_right = ps.rcPaint.right.min((width * s).ceil() as i32);
            let clip_bottom = ps.rcPaint.bottom.min((height * s).ceil() as i32);
            let bw = clip_right - clip_left;
            let bh = clip_bottom - clip_top;
            if bw > 0 && bh > 0 {
                let dc = CreateCompatibleDC(screen);
                let bmp = CreateCompatibleBitmap(screen, bw, bh);
                let old = SelectObject(dc, bmp);
                let mut g = null_mut();
                if GdipCreateFromHDC(dc, &mut g) == 0 {
                    GdipGraphicsClear(g, background);
                    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                    GdipScaleWorldTransform(g, s, s, MatrixOrderPrepend);
                    GdipTranslateWorldTransform(
                        g,
                        -(clip_left as f32) / s,
                        -(clip_top as f32) / s,
                        MatrixOrderPrepend,
                    );
                    let mut canvas = Canvas {
                        g,
                        labels: Vec::new(),
                    };
                    draw(&mut canvas);
                    GdipDeleteGraphics(g);
                    SetBkMode(dc, TRANSPARENT as i32);
                    for (r, label, size, weight, color, align) in canvas.labels {
                        let left = (r.x * s).round() as i32 - clip_left;
                        let top = (r.y * s).round() as i32 - clip_top;
                        let right = ((r.x + r.w) * s).round() as i32 - clip_left;
                        let bottom = ((r.y + r.h) * s).round() as i32 - clip_top;
                        if right <= 0 || bottom <= 0 || left >= bw || top >= bh {
                            continue;
                        }
                        let font = cached_font(-(size * s).round() as i32, weight);
                        let old_font = if !font.is_null() {
                            SelectObject(dc, font)
                        } else {
                            null_mut()
                        };
                        SetTextColor(dc, color.swap_bytes() >> 8);
                        let text: Vec<_> = label.encode_utf16().collect();
                        let mut rect = RECT {
                            left,
                            top,
                            right,
                            bottom,
                        };
                        DrawTextW(
                            dc,
                            text.as_ptr(),
                            text.len() as i32,
                            &mut rect,
                            align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                        );
                        if !old_font.is_null() {
                            SelectObject(dc, old_font);
                        }
                    }
                    BitBlt(screen, clip_left, clip_top, bw, bh, dc, 0, 0, SRCCOPY);
                }
                SelectObject(dc, old);
                DeleteObject(bmp);
                DeleteDC(dc);
            }
            EndPaint(hwnd, &ps);
        }
    }

    pub fn text(&mut self, r: Rect, label: impl Into<String>, size: f32, weight: i32, color: u32) {
        self.text_aligned(r, label, size, weight, color, DT_CENTER);
    }

    pub fn text_aligned(
        &mut self,
        r: Rect,
        label: impl Into<String>,
        size: f32,
        weight: i32,
        color: u32,
        align: u32,
    ) {
        self.labels
            .push((r, label.into(), size, weight, color, align));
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

    fn linear_brush(
        &self,
        p1: PointF,
        p2: PointF,
        stops: &[(f32, u32)],
        draw: impl FnOnce(*mut GpBrush),
    ) {
        if stops.len() < 2 {
            return;
        }
        let colors: Vec<u32> = stops.iter().map(|&(_, c)| c).collect();
        let positions: Vec<f32> = stops.iter().map(|&(p, _)| p).collect();
        unsafe {
            let mut brush = null_mut();
            if GdipCreateLineBrush(
                &p1,
                &p2,
                colors[0],
                *colors.last().unwrap(),
                WrapModeTileFlipXY,
                &mut brush,
            ) == 0
            {
                GdipSetLinePresetBlend(
                    brush,
                    colors.as_ptr(),
                    positions.as_ptr(),
                    stops.len() as i32,
                );
                draw(brush.cast());
                GdipDeleteBrush(brush.cast());
            }
        }
    }

    fn rounded_path(rect: Rect, r: f32, draw: impl FnOnce(*mut GpPath)) {
        let Rect { x, y, w, h } = rect;
        let r = r.min(w / 2.).min(h / 2.);
        let d = r * 2.;
        if d <= 0. {
            return;
        }
        unsafe {
            let mut p = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p) == 0 {
                for (px, py, angle) in [
                    (x, y, 180.),
                    (x + w - d, y, 270.),
                    (x + w - d, y + h - d, 0.),
                    (x, y + h - d, 90.),
                ] {
                    GdipAddPathArc(p, px, py, d, d, angle, 90.);
                }
                GdipClosePathFigure(p);
                draw(p);
                GdipDeletePath(p);
            }
        }
    }

    pub fn gradient_rect(&self, rect: Rect, vertical: bool, stops: &[(f32, u32)]) {
        if rect.w <= 0. || rect.h <= 0. {
            return;
        }
        let p1 = PointF {
            X: rect.x,
            Y: rect.y,
        };
        let p2 = if vertical {
            PointF {
                X: rect.x,
                Y: rect.y + rect.h,
            }
        } else {
            PointF {
                X: rect.x + rect.w,
                Y: rect.y,
            }
        };
        self.linear_brush(p1, p2, stops, |b| unsafe {
            GdipFillRectangle(self.g, b, rect.x, rect.y, rect.w, rect.h);
        });
    }

    pub fn gradient_line(&self, x1: f32, x2: f32, y: f32, width: f32, stops: &[(f32, u32)]) {
        if x2 <= x1 + 0.25 {
            return;
        }
        let p1 = PointF { X: x1 - 1., Y: y };
        let p2 = PointF { X: x2 + 1., Y: y };
        self.linear_brush(p1, p2, stops, |b| unsafe {
            let mut pen = null_mut();
            if GdipCreatePen2(b, width, UnitPixel, &mut pen) == 0 {
                GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
                let pts = [PointF { X: x1, Y: y }, PointF { X: x2, Y: y }];
                GdipDrawLines(self.g, pen, pts.as_ptr(), 2);
                GdipDeletePen(pen);
            }
        });
    }

    pub fn band_glow(&self, x1: f32, x2: f32, y: f32, rgb: u32, strength: f32) {
        if x2 <= x1 + 0.5 {
            return;
        }
        let rgb = rgb & 0x00ff_ffff;
        for (width, alpha) in [(16., 0.10), (11., 0.16), (7.5, 0.24), (4.8, 0.34)] {
            let a = ((alpha * strength * 255.).round() as u32).min(255);
            self.line([(x1, y), (x2, y)], width, (a << 24) | rgb);
        }
    }

    pub fn radial_glow(&self, x: f32, y: f32, rx: f32, ry: f32, center_color: u32) {
        if rx <= 0. || ry <= 0. {
            return;
        }
        unsafe {
            let mut path = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) == 0 {
                GdipAddPathEllipse(path, x - rx, y - ry, rx * 2., ry * 2.);
                let mut brush = null_mut();
                if GdipCreatePathGradientFromPath(path, &mut brush) == 0 {
                    let center = PointF { X: x, Y: y };
                    GdipSetPathGradientCenterPoint(brush, &center);
                    GdipSetPathGradientCenterColor(brush, center_color);
                    let surround = center_color & 0x00ff_ffff;
                    let mut count = 1;
                    GdipSetPathGradientSurroundColorsWithCount(brush, &surround, &mut count);
                    GdipFillPath(self.g, brush.cast(), path);
                    GdipDeleteBrush(brush.cast());
                }
                GdipDeletePath(path);
            }
        }
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, color: u32) {
        self.brush(color, |b| unsafe {
            GdipFillEllipse(self.g, b, x - r, y - r, r * 2., r * 2.);
        });
    }

    pub fn circle_stroke(&self, x: f32, y: f32, r: f32, width: f32, color: u32) {
        self.pen(color, width, |p| unsafe {
            GdipDrawEllipse(self.g, p, x - r, y - r, r * 2., r * 2.);
        });
    }

    pub fn rounded(&self, rect: Rect, r: f32, color: u32) {
        self.brush(color, |b| {
            Self::rounded_path(rect, r, |p| unsafe {
                GdipFillPath(self.g, b, p);
            });
        });
    }

    pub fn rounded_stroke(&self, rect: Rect, r: f32, width: f32, color: u32) {
        self.pen(color, width, |pen| {
            Self::rounded_path(rect, r, |p| unsafe {
                GdipDrawPath(self.g, pen, p);
            });
        });
    }

    pub fn rounded_gradient(&self, rect: Rect, r: f32, stops: &[(f32, u32)]) {
        let p1 = PointF {
            X: rect.x,
            Y: rect.y,
        };
        let p2 = PointF {
            X: rect.x + rect.w,
            Y: rect.y,
        };
        self.linear_brush(p1, p2, stops, |b| {
            Self::rounded_path(rect, r, |p| unsafe {
                GdipFillPath(self.g, b, p);
            });
        });
    }

    pub fn polygon_soft<const N: usize>(&self, points: [(f32, f32); N], stroke: f32, color: u32) {
        let pts = points.map(|(x, y)| PointF { X: x, Y: y });
        self.brush(color, |b| unsafe {
            GdipFillPolygon(self.g, b, pts.as_ptr(), N as i32, FillModeAlternate);
        });
        self.pen(color, stroke, |p| unsafe {
            GdipDrawPolygon(self.g, p, pts.as_ptr(), N as i32);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_font_reuses_and_differentiates_handles() {
        let a1 = cached_font(-14, FW_NORMAL as i32);
        let a2 = cached_font(-14, FW_NORMAL as i32);
        let b = cached_font(-16, FW_NORMAL as i32);
        let c = cached_font(-14, FW_SEMIBOLD as i32);

        assert!(!a1.is_null());
        assert_eq!(a1, a2);
        assert!(!b.is_null());
        assert_ne!(a1, b);
        assert!(!c.is_null());
        assert_ne!(a1, c);
        assert_ne!(b, c);
    }
}
