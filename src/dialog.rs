use crate::window::wide;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
};

pub fn choose(hwnd: HWND, save: Option<(&str, &str)>) -> Result<Option<PathBuf>, String> {
    let mut buffer = vec![0u16; 32768];
    let (filter, extension, flags) = if let Some((name, ext)) = save {
        let name = wide(name);
        if name.len() >= buffer.len() {
            return Err("Filename too long.".into());
        }
        buffer[..name.len()].copy_from_slice(&name);
        (
            wide(&format!("{} video\0*.{ext}\0", ext.to_uppercase())),
            wide(ext),
            0,
        )
    } else {
        (
            wide(
                "Video files\0*.mp4;*.mkv;*.mov;*.webm;*.avi;*.wmv;*.m4v;*.mpeg;*.mpg;*.ts;*.mts;*.m2ts;*.flv;*.ogv;*.3gp\0All files\0*.*\0",
            ),
            wide(""),
            OFN_FILEMUSTEXIST,
        )
    };
    let mut info = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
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

pub fn menu(hwnd: HWND, labels: &[String], selected: usize) -> Option<usize> {
    unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return None;
        }
        for (i, label) in labels.iter().enumerate() {
            AppendMenuW(
                popup,
                if i == selected { MF_CHECKED } else { MF_STRING },
                i + 1,
                wide(label).as_ptr(),
            );
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let item = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(popup);
        (item as usize).checked_sub(1)
    }
}
