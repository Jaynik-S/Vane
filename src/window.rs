use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use vane::{
    settings::WindowBounds,
    timeline::Timeline,
    ui::{Layout, Rect, View},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub fn fullscreen(hwnd: HWND, saved: &mut WINDOWPLACEMENT, enable: bool) {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        if enable {
            saved.length = size_of::<WINDOWPLACEMENT>() as u32;
            GetWindowPlacement(hwnd, saved);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
            let r = info.rcMonitor;
            SetWindowLongW(hwnd, GWL_STYLE, (style & !WS_OVERLAPPEDWINDOW) as i32);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                flags,
            );
        } else {
            SetWindowLongW(hwnd, GWL_STYLE, (style | WS_OVERLAPPEDWINDOW) as i32);
            SetWindowPlacement(hwnd, saved);
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                flags | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
}

pub fn cursor(view: &View) {
    use vane::ui::Action::*;
    unsafe {
        let icon = match view.hover {
            _ if view.hidden => null_mut(),
            None | Some(Video) => LoadCursorW(null_mut(), IDC_ARROW),
            Some(Handle(_)) => LoadCursorW(null_mut(), IDC_SIZEWE),
            Some(_) => LoadCursorW(null_mut(), IDC_HAND),
        };
        SetCursor(icon);
    }
}

pub const CLOSE: u32 = WM_APP + 2;
const VIDEO_ID: i32 = 101;

// Win32 may send WM_SIZE/WM_PAINT recursively (e.g. during a system dialog).
// Keep only a paint snapshot here, never a reference into the mutable player.
thread_local! { static VIEW: RefCell<View> = RefCell::new(View::default()); }

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn scale(hwnd: HWND) -> f32 {
    unsafe { GetDpiForWindow(hwnd) as f32 / 96. }
}

pub fn layout(hwnd: HWND, view: &View) -> Layout {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    let s = scale(hwnd);
    Layout::new(view, rect.right as f32 / s, rect.bottom as f32 / s)
}

fn resize(hwnd: HWND) {
    unsafe {
        let video = GetDlgItem(hwnd, VIDEO_ID);
        if video.is_null() {
            return;
        }
        let p = VIEW.with_borrow(|v| layout(hwnd, v));
        let s = scale(hwnd);
        SetWindowPos(
            video,
            null_mut(),
            0,
            0,
            (p.width * s).round() as i32,
            (p.top * s).round() as i32,
            SWP_NOACTIVATE
                | SWP_NOZORDER
                | if p.top > 0. {
                    SWP_SHOWWINDOW
                } else {
                    SWP_HIDEWINDOW
                },
        );
        InvalidateRect(hwnd, null(), 0);
    }
}

fn playhead_pixel(track: Rect, time: &Timeline, position: f64, scale: f32) -> i32 {
    ((track.x + track.w * time.fraction(position) as f32) * scale).round() as i32
}

fn track_repaint_needed(
    track: Rect,
    time: &Timeline,
    previous: f64,
    current: f64,
    scale: f32,
) -> bool {
    playhead_pixel(track, time, previous, scale) != playhead_pixel(track, time, current, scale)
}

pub fn refresh(hwnd: HWND, view: &View) {
    enum Repaint {
        None,
        Resize,
        Full,
        Band(RECT),
    }

    let repaint = VIEW.with_borrow_mut(|v| {
        if v == view {
            return Repaint::None;
        }
        let old = (v.playing_file, v.hidden);
        let previous = v.time.position();
        v.time.set_position(view.time.position());
        let second = |t: f64| (t * 1000.).round() as u64 / 1000;
        let track_only =
            v.playing_file && v == view && second(previous) == second(view.time.position());
        if track_only && !view.hidden {
            let s = scale(hwnd);
            let p = layout(hwnd, view);
            if !track_repaint_needed(p.track, &view.time, previous, view.time.position(), s) {
                v.time.set_position(previous);
                return Repaint::None;
            }
            v.clone_from(view);
            let band = RECT {
                left: ((p.track.x - 16.).max(0.) * s).floor() as i32,
                top: (p.top * s).floor() as i32,
                right: ((p.track.x + p.track.w + 16.).min(p.width) * s).ceil() as i32,
                bottom: (p.height * s).ceil() as i32,
            };
            return Repaint::Band(band);
        }
        v.clone_from(view);
        if old != (v.playing_file, v.hidden) {
            Repaint::Resize
        } else if !view.hidden {
            Repaint::Full
        } else {
            Repaint::None
        }
    });
    match repaint {
        Repaint::None => {}
        Repaint::Resize => resize(hwnd),
        Repaint::Full => unsafe {
            InvalidateRect(hwnd, null(), 0);
        },
        Repaint::Band(band) => unsafe {
            InvalidateRect(hwnd, &band, 0);
        },
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_GETMINMAXINFO => {
                let s = scale(hwnd);
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: (740. * s) as i32,
                    y: (426. * s) as i32,
                };
            }
            WM_DPICHANGED => {
                let r = &*(l as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            WM_SIZE if w != SIZE_MINIMIZED as usize => resize(hwnd),
            WM_EXITSIZEMOVE | WM_EXITMENULOOP => {
                // These modal loops dispatch WAKE directly to this procedure,
                // bypassing App::message. A pending mpv queue won't wake us
                // again until drained, including when quit is requested.
                PostMessageW(hwnd, vane::player::WAKE, 0, 0);
                return DefWindowProcW(hwnd, msg, w, l);
            }
            WM_ERASEBKGND => return 1,
            WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
                VIEW.with_borrow(cursor);
                return 1;
            }
            WM_PAINT => {
                VIEW.with_borrow(|v| crate::paint::draw(hwnd, v, &layout(hwnd, v), scale(hwnd)))
            }
            WM_CLOSE => {
                PostMessageW(hwnd, CLOSE, 0, 0);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}

pub fn bounds(hwnd: HWND, fullscreen: bool, placement: &WINDOWPLACEMENT) -> Option<WindowBounds> {
    unsafe {
        let rect = if !fullscreen && IsIconic(hwnd) == 0 && IsZoomed(hwnd) == 0 {
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r) == 0 {
                return None;
            }
            r
        } else {
            let normal = if fullscreen {
                placement.rcNormalPosition
            } else {
                let mut wp = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                if GetWindowPlacement(hwnd, &mut wp) == 0 {
                    return None;
                }
                wp.rcNormalPosition
            };
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (dx, dy) =
                if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info)
                    != 0
                {
                    (
                        info.rcWork.left - info.rcMonitor.left,
                        info.rcWork.top - info.rcMonitor.top,
                    )
                } else {
                    (0, 0)
                };
            RECT {
                left: normal.left + dx,
                top: normal.top + dy,
                right: normal.right + dx,
                bottom: normal.bottom + dy,
            }
        };
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        (width > 0 && height > 0).then_some(WindowBounds {
            x: rect.left,
            y: rect.top,
            width,
            height,
        })
    }
}

pub fn create(saved: Option<WindowBounds>) -> Result<(HWND, HWND), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hIcon: LoadIconW(instance, std::ptr::without_provenance(1)),
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: w!("Vane.Player"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            style: CS_DBLCLKS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let s = GetDpiForSystem() as f32 / 96.;
        let (x, y, width, height) = if let Some(bounds) = saved {
            let min_w = (740. * s) as i32;
            let min_h = (426. * s) as i32;
            let rect = RECT {
                left: bounds.x,
                top: bounds.y,
                right: bounds.x.saturating_add(bounds.width),
                bottom: bounds.y.saturating_add(bounds.height),
            };
            let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let clamped = if GetMonitorInfoW(monitor, &mut info) != 0 {
                let work = info.rcWork;
                bounds.clamp_to_work_area(
                    work.left,
                    work.top,
                    work.right,
                    work.bottom,
                    min_w,
                    min_h,
                )
            } else {
                bounds.clamp_to_work_area(
                    0,
                    0,
                    GetSystemMetrics(SM_CXSCREEN),
                    GetSystemMetrics(SM_CYSCREEN),
                    min_w,
                    min_h,
                )
            };
            (clamped.x, clamped.y, clamped.width, clamped.height)
        } else {
            (
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                ((960. * s) as i32).min(GetSystemMetrics(SM_CXSCREEN)),
                ((664. * s) as i32).min(GetSystemMetrics(SM_CYSCREEN) - 64),
            )
        };
        let hwnd = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            class.lpszClassName,
            w!("Vane"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let dark: i32 = 1;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            4,
        );
        // Harmonize Windows 11 title bar and border with Sundial's warm obsidian-umber.
        let caption: u32 = 0x000d111a; // RGB(0x1a, 0x11, 0x0d)
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            (&caption as *const u32).cast(),
            4,
        );
        let border: u32 = 0x00162033; // RGB(0x33, 0x20, 0x16)
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const u32).cast(),
            4,
        );
        // The host consumes input. mpv's nested window only presents frames.
        let video = CreateWindowExW(
            0,
            w!("STATIC"),
            null(),
            WS_CHILD | WS_DISABLED | WS_CLIPCHILDREN,
            0,
            0,
            width,
            height,
            hwnd,
            VIDEO_ID as HMENU,
            instance,
            null(),
        );
        if video.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        Ok((hwnd, video))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track() -> Rect {
        Rect {
            x: 146.,
            y: 0.,
            w: 500.,
            h: 30.,
        }
    }

    fn timeline_with_duration(seconds: f64) -> Timeline {
        let mut time = Timeline::default();
        time.set_duration(seconds);
        time
    }

    #[test]
    fn subpixel_movement_skips_repaint() {
        let track = sample_track();
        let time = timeline_with_duration(100.0);
        // 500 DIP / 100 s = 5 DIP/s, so 0.05 s moves 0.25 px at 1x scale.
        assert!(!track_repaint_needed(track, &time, 10.0, 10.05, 1.0));
        assert!(!track_repaint_needed(track, &time, 10.0, 10.08, 1.0));
    }

    #[test]
    fn crossing_next_physical_pixel_triggers_repaint() {
        let track = sample_track();
        let time = timeline_with_duration(100.0);
        // At 10.0 s -> 196.0 px; at 10.12 s -> 196.6 px (rounds to 197).
        assert_eq!(playhead_pixel(track, &time, 10.0, 1.0), 196);
        assert_eq!(playhead_pixel(track, &time, 10.12, 1.0), 197);
        assert!(track_repaint_needed(track, &time, 10.0, 10.12, 1.0));
        assert!(track_repaint_needed(track, &time, 10.12, 10.0, 1.0));
    }

    #[test]
    fn high_dpi_detects_half_dip_physical_pixel() {
        let track = sample_track();
        let time = timeline_with_duration(100.0);
        // 9.96 s -> 195.8 DIP, 10.06 s -> 196.3 DIP (delta = 0.5 DIP).
        // At 1x: both round to 196 px. At 2x: 391.6 -> 392 px vs 392.6 -> 393 px.
        assert!(!track_repaint_needed(track, &time, 9.96, 10.06, 1.0));
        assert_eq!(playhead_pixel(track, &time, 9.96, 2.0), 392);
        assert_eq!(playhead_pixel(track, &time, 10.06, 2.0), 393);
        assert!(track_repaint_needed(track, &time, 9.96, 10.06, 2.0));
    }

    #[test]
    fn zero_duration_is_safe() {
        let track = sample_track();
        let time = Timeline::default();
        assert_eq!(playhead_pixel(track, &time, 0.0, 1.0), 146);
        assert_eq!(playhead_pixel(track, &time, 5.0, 1.0), 146);
        assert!(!track_repaint_needed(track, &time, 0.0, 5.0, 1.0));
        assert!(!track_repaint_needed(track, &time, 0.0, 5.0, 2.0));
    }
}
