//! Shared Sundial-styled modal popup window host and surface chrome.
use crate::canvas::Canvas;
use std::{
    ptr::{from_mut, null, null_mut},
    sync::OnceLock,
};
use vane::ui::Rect;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

pub const BG: u32 = 0xff1c100b;
pub const SILK: [(f32, u32); 3] = [(0.0, 0xff22140d), (0.5, 0xff200e14), (1.0, 0xff32180d)];
pub const SHEEN: [(f32, u32); 2] = [(0.0, 0x18ffd29a), (1.0, 0x00ffd29a)];
pub const BORDER: u32 = 0x48ffd29a;
pub const FG: u32 = 0xfffff7e8;
pub const BRASS: u32 = 0xffffd29a;
// Warm muted bronze 1px DWM border harmonizing with Sundial silk: RGB(0x4c, 0x34, 0x24).
pub const DWM_BORDER: u32 = 0x0024344c;

pub fn paint_surface(c: &mut Canvas, width: f32, height: f32, sheen_height: f32) {
    c.gradient_rect(
        Rect {
            x: 0.,
            y: 0.,
            w: width,
            h: height,
        },
        false,
        &SILK,
    );
    c.gradient_rect(
        Rect {
            x: 0.,
            y: 0.,
            w: width,
            h: sheen_height,
        },
        true,
        &SHEEN,
    );
    c.rounded_stroke(
        Rect {
            x: 0.5,
            y: 0.5,
            w: width - 1.,
            h: height - 1.,
        },
        7.5,
        1.0,
        BORDER,
    );
}

pub fn clamp_to_monitor(
    (mut x, mut y): (i32, i32),
    (pw, ph): (i32, i32),
    ref_pt: POINT,
    margin: i32,
    flip_below_ref: bool,
) -> (i32, i32) {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromPoint(ref_pt, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let work = info.rcWork;
            if flip_below_ref && y < work.top + margin {
                y = ref_pt.y.min(work.bottom - margin - ph);
            }
            x = x.clamp(
                work.left + margin,
                (work.right - margin - pw).max(work.left + margin),
            );
            y = y.clamp(
                work.top + margin,
                (work.bottom - margin - ph).max(work.top + margin),
            );
        }
    }
    (x, y)
}

pub trait PopupHandler {
    fn is_done(&self) -> bool;
    fn dismiss(&mut self);
    fn allow_outside_dismiss(&self) -> bool {
        true
    }
    fn dismiss_on_wheel(&self) -> bool {
        false
    }
    fn handle_message(&mut self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT>;
}

struct Dispatch<'a>(*mut (dyn PopupHandler + 'a));

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dispatch<'_>;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, w, l);
        }
        let handler = &mut *(*ptr).0;
        match msg {
            WM_ERASEBKGND => 1,
            WM_ACTIVATE
                if (w & 0xffff) as u32 == WA_INACTIVE && handler.allow_outside_dismiss() =>
            {
                handler.dismiss();
                0
            }
            WM_CANCELMODE | WM_KILLFOCUS if handler.allow_outside_dismiss() => {
                handler.dismiss();
                0
            }
            _ => handler
                .handle_message(hwnd, msg, w, l)
                .unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l)),
        }
    }
}

fn ensure_class() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(popup_proc),
            hInstance: instance,
            lpszClassName: w!("Vane.Popup"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&class) != 0
    })
}

pub fn run<H: PopupHandler>(
    owner: HWND,
    (x, y): (i32, i32),
    (pw, ph): (i32, i32),
    handler: &mut H,
) {
    if !ensure_class() {
        return;
    }
    unsafe {
        let instance = GetModuleHandleW(null());
        let popup = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("Vane.Popup"),
            null(),
            WS_POPUP | WS_CLIPSIBLINGS,
            x,
            y,
            pw,
            ph,
            owner,
            null_mut(),
            instance,
            null(),
        );
        if popup.is_null() {
            return;
        }

        let dark: i32 = 1;
        DwmSetWindowAttribute(
            popup,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            4,
        );
        let corner = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            popup,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            4,
        );
        let border: u32 = DWM_BORDER;
        DwmSetWindowAttribute(
            popup,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const u32).cast(),
            4,
        );

        let mut dispatch = Dispatch(from_mut(handler as &mut dyn PopupHandler));
        SetWindowLongPtrW(popup, GWLP_USERDATA, from_mut(&mut dispatch) as isize);
        ShowWindow(popup, SW_SHOW);
        UpdateWindow(popup);

        let mut msg = MSG::default();
        while !(*dispatch.0).is_done() {
            let status = GetMessageW(&mut msg, null_mut(), 0, 0);
            if status <= 0 {
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if msg.hwnd == owner && msg.message == WM_CLOSE {
                (*dispatch.0).dismiss();
                PostMessageW(owner, WM_CLOSE, msg.wParam, msg.lParam);
                break;
            }
            if msg.hwnd == owner && msg.message == WM_TIMER && msg.wParam == 2 {
                continue;
            }
            if (*dispatch.0).allow_outside_dismiss()
                && msg.hwnd != popup
                && (matches!(
                    msg.message,
                    WM_LBUTTONDOWN
                        | WM_RBUTTONDOWN
                        | WM_MBUTTONDOWN
                        | WM_NCLBUTTONDOWN
                        | WM_NCRBUTTONDOWN
                ) || (msg.message == WM_MOUSEWHEEL && (*dispatch.0).dismiss_on_wheel()))
            {
                (*dispatch.0).dismiss();
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(popup, GWLP_USERDATA, 0);
        DestroyWindow(popup);
        PostMessageW(owner, vane::player::WAKE, 0, 0);
    }
}
