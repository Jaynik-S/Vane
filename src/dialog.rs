use crate::{canvas::Canvas, window};
use std::{
    ffi::{OsString, c_void},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::OnceLock,
};
use vane::ui::Rect;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{
            Controls::{Dialogs::*, WM_MOUSELEAVE},
            Input::KeyboardAndMouse::*,
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{GUID, HRESULT, w},
};

const PAD_X: f32 = 6.;
const PAD_Y: f32 = 6.;
const ROW_H: f32 = 28.;
const ROW_GAP: f32 = 2.;

const MENU_BG: u32 = 0xff1c100b;
const MENU_SILK: [(f32, u32); 3] = [(0.0, 0xff22140d), (0.5, 0xff200e14), (1.0, 0xff32180d)];
const MENU_SHEEN: [(f32, u32); 2] = [(0.0, 0x18ffd29a), (1.0, 0x00ffd29a)];
const MENU_BORDER: u32 = 0x48ffd29a;
const ROW_SELECTED: u32 = 0x22ff9d47;
const ROW_SELECTED_HOT: u32 = 0x38ff9d47;
const ROW_HOT: u32 = 0x24ffd29a;
const DOT_GLOW: u32 = 0x68ff9d47;
const DOT_GOLD: u32 = 0xffffe297;
const TEXT_SELECTED: u32 = 0xffffd29a;
const TEXT_HOT: u32 = 0xfffff7e8;
const TEXT_IDLE: u32 = 0xffe4d5c3;

pub fn choose(
    hwnd: HWND,
    save: Option<(&str, &str)>,
    initial_dir: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let mut buffer = vec![0u16; 32768];
    let (filter, extension, flags) = if let Some((name, ext)) = save {
        let name = window::wide(name);
        if name.len() >= buffer.len() {
            return Err("Filename too long.".into());
        }
        buffer[..name.len()].copy_from_slice(&name);
        (
            window::wide(&format!("{} video\0*.{ext}\0", ext.to_uppercase())),
            window::wide(ext),
            0,
        )
    } else {
        (
            window::wide(
                "Video files\0*.mp4;*.mkv;*.mov;*.webm;*.avi;*.wmv;*.m4v;*.mpeg;*.mpg;*.ts;*.mts;*.m2ts;*.flv;*.ogv;*.3gp\0All files\0*.*\0",
            ),
            window::wide(""),
            OFN_FILEMUSTEXIST,
        )
    };
    let dir_wide = initial_dir
        .filter(|p| p.is_dir())
        .map(|p| window::wide(&p.to_string_lossy()));
    let mut info = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        lpstrInitialDir: dir_wide.as_ref().map_or(null(), |d| d.as_ptr()),
        lpstrDefExt: extension.as_ptr(),
        Flags: flags | OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY,
        ..Default::default()
    };
    unsafe {
        let ok = if save.is_some() {
            GetSaveFileNameW(&mut info)
        } else {
            GetOpenFileNameW(&mut info)
        };
        if ok == 0 {
            let error = CommDlgExtendedError();
            return if error == 0 {
                Ok(None)
            } else {
                Err(format!("File dialog failed ({error})."))
            };
        }
    }
    let n = buffer.iter().position(|&u| u == 0).unwrap_or(buffer.len());
    Ok(Some(OsString::from_wide(&buffer[..n]).into()))
}

const IID_IFILE_OPEN_DIALOG: GUID = GUID::from_u128(0xd57c7288_d4ad_4768_be02_9d969532d960);
const HRESULT_CANCELLED: HRESULT = 0x800704C7u32 as i32;

#[repr(C)]
struct ComFileOpenDialog {
    vtbl: *const IFileOpenDialogVtbl,
}

#[repr(C)]
#[allow(dead_code)]
struct IFileOpenDialogVtbl {
    query_interface:
        unsafe extern "system" fn(*mut ComFileOpenDialog, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut ComFileOpenDialog) -> u32,
    release: unsafe extern "system" fn(*mut ComFileOpenDialog) -> u32,
    show: unsafe extern "system" fn(*mut ComFileOpenDialog, HWND) -> HRESULT,
    _set_file_types: *const c_void,
    _set_file_type_index: *const c_void,
    _get_file_type_index: *const c_void,
    _advise: *const c_void,
    _unadvise: *const c_void,
    set_options:
        unsafe extern "system" fn(*mut ComFileOpenDialog, FILEOPENDIALOGOPTIONS) -> HRESULT,
    get_options:
        unsafe extern "system" fn(*mut ComFileOpenDialog, *mut FILEOPENDIALOGOPTIONS) -> HRESULT,
    _set_default_folder: *const c_void,
    _set_folder: *const c_void,
    _get_folder: *const c_void,
    _get_current_selection: *const c_void,
    _set_file_name: *const c_void,
    _get_file_name: *const c_void,
    set_title: unsafe extern "system" fn(*mut ComFileOpenDialog, *const u16) -> HRESULT,
    _set_ok_button_label: *const c_void,
    _set_file_name_label: *const c_void,
    get_result:
        unsafe extern "system" fn(*mut ComFileOpenDialog, *mut *mut ComShellItem) -> HRESULT,
}

#[repr(C)]
struct ComShellItem {
    vtbl: *const IShellItemVtbl,
}

#[repr(C)]
#[allow(dead_code)]
struct IShellItemVtbl {
    query_interface:
        unsafe extern "system" fn(*mut ComShellItem, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut ComShellItem) -> u32,
    release: unsafe extern "system" fn(*mut ComShellItem) -> u32,
    _bind_to_handler: *const c_void,
    _get_parent: *const c_void,
    get_display_name: unsafe extern "system" fn(*mut ComShellItem, SIGDN, *mut *mut u16) -> HRESULT,
}

struct ComGuard {
    uninit: bool,
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

struct DialogGuard(*mut ComFileOpenDialog);

impl Drop for DialogGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ((*(*self.0).vtbl).release)(self.0);
            }
        }
    }
}

struct ShellItemGuard(*mut ComShellItem);

impl Drop for ShellItemGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ((*(*self.0).vtbl).release)(self.0);
            }
        }
    }
}

struct CoTaskMemGuard(*mut u16);

impl Drop for CoTaskMemGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CoTaskMemFree(self.0.cast());
            }
        }
    }
}

pub fn choose_folder(hwnd: HWND, title: &str) -> Option<PathBuf> {
    unsafe {
        let init_hr = CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let _com = if init_hr == S_OK || init_hr == S_FALSE {
            ComGuard { uninit: true }
        } else if init_hr == RPC_E_CHANGED_MODE {
            ComGuard { uninit: false }
        } else {
            return choose_folder_legacy(hwnd, title);
        };

        let mut raw_dialog: *mut c_void = null_mut();
        let create_hr = CoCreateInstance(
            &FileOpenDialog,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IFILE_OPEN_DIALOG,
            &mut raw_dialog,
        );
        if create_hr < 0 || raw_dialog.is_null() {
            return choose_folder_legacy(hwnd, title);
        }
        let dialog = DialogGuard(raw_dialog.cast::<ComFileOpenDialog>());
        let vtbl = &*(*dialog.0).vtbl;

        let mut options: FILEOPENDIALOGOPTIONS = 0;
        if (vtbl.get_options)(dialog.0, &mut options) < 0
            || (vtbl.set_options)(
                dialog.0,
                options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
            ) < 0
        {
            drop(dialog);
            return choose_folder_legacy(hwnd, title);
        }
        let title_w = window::wide(title);
        let _ = (vtbl.set_title)(dialog.0, title_w.as_ptr());

        let show_hr = (vtbl.show)(dialog.0, hwnd);
        if show_hr == HRESULT_CANCELLED || show_hr < 0 {
            return None;
        }

        let mut raw_item: *mut ComShellItem = null_mut();
        if (vtbl.get_result)(dialog.0, &mut raw_item) < 0 || raw_item.is_null() {
            return None;
        }
        let item = ShellItemGuard(raw_item);

        let mut raw_path: *mut u16 = null_mut();
        let name_hr =
            ((*(*item.0).vtbl).get_display_name)(item.0, SIGDN_FILESYSPATH, &mut raw_path);
        let path_guard = CoTaskMemGuard(raw_path);
        if name_hr < 0 || path_guard.0.is_null() {
            return None;
        }

        let mut len = 0usize;
        while *path_guard.0.add(len) != 0 {
            len += 1;
        }
        if len == 0 {
            return None;
        }
        let slice = std::slice::from_raw_parts(path_guard.0, len);
        Some(OsString::from_wide(slice).into())
    }
}

fn choose_folder_legacy(hwnd: HWND, title: &str) -> Option<PathBuf> {
    let title_w = window::wide(title);
    let mut display = vec![0u16; MAX_PATH as usize];
    let info = BROWSEINFOW {
        hwndOwner: hwnd,
        pszDisplayName: display.as_mut_ptr(),
        lpszTitle: title_w.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..Default::default()
    };
    unsafe {
        let pidl = SHBrowseForFolderW(&info);
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = vec![0u16; 32768];
        let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) != 0;
        ILFree(pidl);
        if !ok {
            return None;
        }
        let n = path_buf
            .iter()
            .position(|&u| u == 0)
            .unwrap_or(path_buf.len());
        Some(OsString::from_wide(&path_buf[..n]).into())
    }
}

struct PopupState<'a> {
    labels: &'a [String],
    selected: usize,
    hover: Option<usize>,
    result: Option<usize>,
    done: bool,
    right_aligned: bool,
    scale: f32,
    width: f32,
    height: f32,
}

impl PopupState<'_> {
    fn row_at(&self, y: f32) -> Option<usize> {
        if y < PAD_Y || y >= self.height - PAD_Y {
            return None;
        }
        let pitch = ROW_H + ROW_GAP;
        let rel = y - PAD_Y;
        let idx = (rel / pitch) as usize;
        if idx < self.labels.len() && (rel - idx as f32 * pitch) <= ROW_H {
            Some(idx)
        } else {
            None
        }
    }

    fn step(&mut self, delta: isize) {
        if self.labels.is_empty() {
            return;
        }
        let n = self.labels.len() as isize;
        let start = self
            .hover
            .or_else(|| (self.selected < self.labels.len()).then_some(self.selected));
        let next = match start {
            Some(i) => (i as isize + delta).rem_euclid(n) as usize,
            None if delta >= 0 => 0,
            None => self.labels.len() - 1,
        };
        self.hover = Some(next);
    }

    fn paint(&self, hwnd: HWND) {
        Canvas::paint(
            hwnd,
            self.width,
            self.height,
            0.,
            self.scale,
            MENU_BG,
            |c| {
                c.gradient_rect(
                    Rect {
                        x: 0.,
                        y: 0.,
                        w: self.width,
                        h: self.height,
                    },
                    false,
                    &MENU_SILK,
                );
                c.gradient_rect(
                    Rect {
                        x: 0.,
                        y: 0.,
                        w: self.width,
                        h: 20.,
                    },
                    true,
                    &MENU_SHEEN,
                );
                c.rounded_stroke(
                    Rect {
                        x: 0.5,
                        y: 0.5,
                        w: self.width - 1.,
                        h: self.height - 1.,
                    },
                    7.5,
                    1.0,
                    MENU_BORDER,
                );
                for (i, label) in self.labels.iter().enumerate() {
                    let row_y = PAD_Y + i as f32 * (ROW_H + ROW_GAP);
                    let row = Rect {
                        x: PAD_X,
                        y: row_y,
                        w: self.width - PAD_X * 2.,
                        h: ROW_H,
                    };
                    let selected = i == self.selected;
                    let hot = self.hover == Some(i);
                    if selected && hot {
                        c.rounded(row, 6., ROW_SELECTED_HOT);
                    } else if selected {
                        c.rounded(row, 6., ROW_SELECTED);
                    } else if hot {
                        c.rounded(row, 6., ROW_HOT);
                    }
                    if selected {
                        let dot_x = PAD_X + 12.;
                        let dot_y = row_y + ROW_H / 2.;
                        c.radial_glow(dot_x, dot_y, 9.5, 9.5, DOT_GLOW);
                        c.circle(dot_x, dot_y, 2.5, DOT_GOLD);
                    }
                    let text_rect = Rect {
                        x: PAD_X + 24.,
                        y: row_y,
                        w: (row.w - 36.).max(1.),
                        h: ROW_H,
                    };
                    let (weight, color) = if selected {
                        (600, TEXT_SELECTED)
                    } else if hot {
                        (500, TEXT_HOT)
                    } else {
                        (500, TEXT_IDLE)
                    };
                    let align = if self.right_aligned {
                        DT_RIGHT
                    } else {
                        DT_LEFT
                    };
                    c.text_aligned(text_rect, label, 13.5, weight, color, align);
                }
            },
        );
    }
}

fn measure_max_width(hwnd: HWND, labels: &[String], scale: f32) -> f32 {
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return 80.;
        }
        let font = CreateFontW(
            -(13.5 * scale).round() as i32,
            0,
            0,
            0,
            600,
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
        let old = SelectObject(dc, font);
        let mut max_px = 0i32;
        for label in labels {
            let wide: Vec<u16> = label.encode_utf16().collect();
            let mut size = SIZE::default();
            if GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut size) != 0 {
                max_px = max_px.max(size.cx);
            }
        }
        SelectObject(dc, old);
        DeleteObject(font);
        ReleaseDC(hwnd, dc);
        max_px as f32 / scale
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PopupState<'_>;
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
                let y = (l >> 16) as i16 as f32 / state.scale;
                let hit = state.row_at(y);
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
                let y = (l >> 16) as i16 as f32 / state.scale;
                if let Some(idx) = state.row_at(y) {
                    state.result = Some(idx);
                }
                state.done = true;
            }
            WM_KEYDOWN => match w as u16 {
                VK_ESCAPE => state.done = true,
                VK_UP => {
                    state.step(-1);
                    InvalidateRect(hwnd, null(), 0);
                }
                VK_DOWN => {
                    state.step(1);
                    InvalidateRect(hwnd, null(), 0);
                }
                VK_HOME if !state.labels.is_empty() => {
                    state.hover = Some(0);
                    InvalidateRect(hwnd, null(), 0);
                }
                VK_END if !state.labels.is_empty() => {
                    state.hover = Some(state.labels.len() - 1);
                    InvalidateRect(hwnd, null(), 0);
                }
                VK_RETURN | VK_SPACE => {
                    state.result = state.hover.or_else(|| {
                        (state.selected < state.labels.len()).then_some(state.selected)
                    });
                    state.done = true;
                }
                _ => (),
            },
            WM_ACTIVATE if (w & 0xffff) as u32 == WA_INACTIVE => state.done = true,
            WM_CANCELMODE | WM_KILLFOCUS => state.done = true,
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}

fn ensure_popup_class() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(popup_proc),
            hInstance: instance,
            lpszClassName: w!("Vane.PopupMenu"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&class) != 0
    })
}

pub fn menu(hwnd: HWND, labels: &[String], selected: usize, anchor: Option<Rect>) -> Option<usize> {
    if labels.is_empty() || !ensure_popup_class() {
        return None;
    }
    let scale = window::scale(hwnd);
    let right_aligned = anchor.is_some();
    let max_text = measure_max_width(hwnd, labels, scale);
    let width = if right_aligned {
        (max_text + 54.).max(106.)
    } else {
        (max_text + 56.).max(188.)
    };
    let height =
        PAD_Y * 2. + labels.len() as f32 * ROW_H + labels.len().saturating_sub(1) as f32 * ROW_GAP;
    let pw = (width * scale).round() as i32;
    let ph = (height * scale).round() as i32;

    unsafe {
        let (mut x, mut y, ref_pt) = if let Some(rect) = anchor {
            let mut pt = POINT {
                x: ((rect.x + rect.w / 2.) * scale).round() as i32,
                y: (rect.y * scale).round() as i32,
            };
            ClientToScreen(hwnd, &mut pt);
            let gap = (24. * scale).round() as i32;
            (pt.x - pw / 2, pt.y - gap - ph, pt)
        } else {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            (pt.x, pt.y - ph, pt)
        };

        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromPoint(ref_pt, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let margin = (6. * scale).round() as i32;
            let work = info.rcWork;
            if y < work.top + margin {
                y = if anchor.is_some() {
                    work.top + margin
                } else {
                    ref_pt.y.min(work.bottom - margin - ph)
                };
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

        let instance = GetModuleHandleW(null());
        let popup = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("Vane.PopupMenu"),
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
        if popup.is_null() {
            return None;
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
        // Warm muted bronze 1px border harmonizing with Sundial silk.
        let border: u32 = 0x0024344c; // RGB(0x4c, 0x34, 0x24)
        DwmSetWindowAttribute(
            popup,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const u32).cast(),
            4,
        );

        let mut state = PopupState {
            labels,
            selected,
            hover: None,
            result: None,
            done: false,
            right_aligned,
            scale,
            width,
            height,
        };
        SetWindowLongPtrW(
            popup,
            GWLP_USERDATA,
            (&mut state as *mut PopupState<'_>) as isize,
        );
        ShowWindow(popup, SW_SHOW);
        UpdateWindow(popup);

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
            if msg.hwnd != popup
                && matches!(
                    msg.message,
                    WM_LBUTTONDOWN
                        | WM_RBUTTONDOWN
                        | WM_MBUTTONDOWN
                        | WM_NCLBUTTONDOWN
                        | WM_NCRBUTTONDOWN
                        | WM_MOUSEWHEEL
                )
            {
                state.done = true;
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(popup, GWLP_USERDATA, 0);
        DestroyWindow(popup);
        PostMessageW(hwnd, vane::player::WAKE, 0, 0);
        state.result
    }
}
