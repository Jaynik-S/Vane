use kite::ui::{Layout, View};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};

pub fn draw(hwnd: HWND, v: &View, _: &Layout, _: f32) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let brush = CreateSolidBrush(0x001c1815);
        FillRect(dc, &ps.rcPaint, brush);
        DeleteObject(brush);
        let text = v.notice.as_deref().unwrap_or("Drop a video here");
        let label: Vec<_> = text.encode_utf16().collect();
        SetTextColor(dc, 0x00ffffff);
        SetBkMode(dc, TRANSPARENT as i32);
        DrawTextW(
            dc,
            label.as_ptr(),
            label.len() as i32,
            &mut ps.rcPaint,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER,
        );
        EndPaint(hwnd, &ps);
    }
}
