//! Narrow binding to libmpv client API 2.x. The library stays mapped until
//! process exit. No DLL lookup or decoder allocation happens at app startup.
use std::{
    env,
    ffi::{CStr, CString, c_char, c_void},
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::LibraryLoader::*,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

type Handle = *mut c_void;
type Str = *const c_char;
const FLAG: i32 = 3;
const DOUBLE: i32 = 5;
pub const WAKE: u32 = WM_APP + 1;

#[repr(C)]
struct RawEvent {
    id: i32,
    error: i32,
    tag: u64,
    data: Handle,
}
#[repr(C)]
struct Property {
    _name: Str,
    format: i32,
    value: Handle,
}
#[repr(C)]
struct EndFilePrefix {
    reason: i32,
    error: i32,
}

struct Api {
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> i32,
    destroy: unsafe extern "C" fn(Handle),
    option: unsafe extern "C" fn(Handle, Str, Str) -> i32,
    command: unsafe extern "C" fn(Handle, u64, *const Str) -> i32,
    observe: unsafe extern "C" fn(Handle, u64, Str, i32) -> i32,
    wakeup: unsafe extern "C" fn(Handle, Option<extern "C" fn(Handle)>, Handle),
    wait: unsafe extern "C" fn(Handle, f64) -> *const RawEvent,
    error: unsafe extern "C" fn(i32) -> Str,
}

impl Api {
    fn load() -> Result<Self, String> {
        let path = env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("libmpv-2.dll");
        let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let dll = LoadLibraryExW(
                name.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if dll.is_null() {
                return Err(format!(
                    "Cannot load {}. Check the player installation. {}",
                    path.display(),
                    std::io::Error::last_os_error()
                ));
            }
            // The field types above match include/mpv/client.h from Get-Mpv.ps1.
            macro_rules! symbol {
                ($name:literal) => {{
                    let p = GetProcAddress(dll, concat!("mpv_", $name, "\0").as_ptr())
                        .ok_or_else(|| format!("Missing mpv_{}", $name))?;
                    #[allow(clippy::missing_transmute_annotations)]
                    std::mem::transmute(p)
                }};
            }
            let version: unsafe extern "C" fn() -> u32 = symbol!("client_api_version");
            if version() >> 16 != 2 {
                return Err("Vane needs libmpv API version 2.".into());
            }
            Ok(Self {
                create: symbol!("create"),
                initialize: symbol!("initialize"),
                destroy: symbol!("destroy"),
                option: symbol!("set_option_string"),
                command: symbol!("command_async"),
                observe: symbol!("observe_property"),
                wakeup: symbol!("set_wakeup_callback"),
                wait: symbol!("wait_event"),
                error: symbol!("error_string"),
            })
        }
    }

    fn check(&self, code: i32) -> Result<(), String> {
        if code >= 0 {
            return Ok(());
        }
        Err(unsafe { CStr::from_ptr((self.error)(code)) }
            .to_string_lossy()
            .into_owned())
    }
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Loaded,
    Shutdown,
    Failure(String),
    CommandError(String),
    Position(f64),
    Duration(f64),
    Speed(f64),
    Volume(f64),
    Paused(bool),
    Ended(bool),
    Muted(bool),
}

pub struct Player {
    api: &'static Api,
    handle: Handle,
}

// Invoked from mpv's threads. Don't reenter the player or wait on the UI here.
extern "C" fn wakeup(hwnd: Handle) {
    unsafe {
        PostMessageW(hwnd, WAKE, 0, 0);
    }
}

fn init_options<'a>(
    wid: &'a str,
    hwdec: bool,
    volume: &'a str,
    muted: bool,
) -> [(&'static str, &'a str); 22] {
    [
        ("wid", wid),
        ("config", "no"),
        ("load-scripts", "no"),
        ("osc", "no"),
        ("osd-level", "0"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
        ("cursor-autohide", "no"),
        ("keep-open", "yes"),
        ("vo", "gpu"),
        ("gpu-api", "d3d11"),
        ("swapchain-depth", "1"),
        // Let mpv size the native hwdec surface pool for the VO queue + codec DPB;
        // clamping this too low starves AV1/VP9 D3D11VA fixed pools and drops ref frames.
        ("hwdec-extra-frames", "auto"),
        ("scale", "bilinear"),
        ("dscale", "bilinear"),
        ("hwdec", if hwdec { "auto" } else { "no" }),
        ("vd-lavc-threads", "4"),
        ("cache", "no"),
        ("demuxer-readahead-secs", "0.25"),
        ("volume-max", "100"),
        ("volume", volume),
        ("mute", if muted { "yes" } else { "no" }),
    ]
}

impl Player {
    /// # Safety
    /// Both windows must belong to this process and outlive playback.
    pub unsafe fn new(
        window: HWND,
        video: HWND,
        hwdec: bool,
        volume: i32,
        muted: bool,
    ) -> Result<Self, String> {
        static API: OnceLock<Result<Api, String>> = OnceLock::new();
        let api = API.get_or_init(Api::load).as_ref().map_err(Clone::clone)?;
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("Could not create the playback engine.".into());
        }
        let player = Self { api, handle };
        let wid = (video as isize).to_string();
        let volume = volume.clamp(0, 100).to_string();
        for (key, value) in init_options(&wid, hwdec, &volume, muted) {
            let k = CString::new(key).unwrap();
            let v = CString::new(value).unwrap();
            api.check(unsafe { (api.option)(handle, k.as_ptr(), v.as_ptr()) })
                .map_err(|e| format!("{key}: {e}"))?;
        }
        if let Ok(log) = std::env::var("VANE_MPV_LOG").or_else(|_| std::env::var("KITE_MPV_LOG")) {
            let file = CString::new(log).map_err(|e| e.to_string())?;
            api.check(unsafe { (api.option)(handle, c"log-file".as_ptr(), file.as_ptr()) })?;
        }
        unsafe {
            api.check((api.initialize)(handle))?;
            for (tag, name, format) in [
                (1, c"time-pos", DOUBLE),
                (2, c"duration", DOUBLE),
                (3, c"pause", FLAG),
                (4, c"eof-reached", FLAG),
                (5, c"speed", DOUBLE),
                (6, c"volume", DOUBLE),
                (7, c"mute", FLAG),
            ] {
                api.check((api.observe)(handle, tag, name.as_ptr(), format))?;
            }
            (api.wakeup)(handle, Some(wakeup), window);
        }
        Ok(player)
    }

    pub fn send(&self, args: &[&str]) -> Result<(), String> {
        let strings = args
            .iter()
            .map(|s| CString::new(*s))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let mut ptrs: Vec<_> = strings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(null());
        let loading = args.first() == Some(&"loadfile");
        self.api
            .check(unsafe { (self.api.command)(self.handle, loading as u64, ptrs.as_ptr()) })
    }

    /// Drain to None on every WAKE. Copy each payload before the next wait,
    /// since libmpv invalidates the previous event at that point.
    pub fn poll(&mut self) -> Option<Event> {
        unsafe {
            loop {
                let raw = &*(self.api.wait)(self.handle, 0.0);
                match raw.id {
                    0 => return None,
                    1 => return Some(Event::Shutdown),
                    5 if raw.error < 0 => {
                        let msg = self.api.check(raw.error).unwrap_err();
                        return Some(if raw.tag == 1 {
                            Event::Failure(msg)
                        } else {
                            Event::CommandError(msg)
                        });
                    }
                    7 => {
                        let end = &*raw.data.cast::<EndFilePrefix>();
                        if end.reason == 4 {
                            return Some(Event::Failure(
                                self.api
                                    .check(end.error)
                                    .err()
                                    .unwrap_or_else(|| "Playback failed".into()),
                            ));
                        }
                    }
                    8 => return Some(Event::Loaded),
                    22 => {
                        let p = &*raw.data.cast::<Property>();
                        if p.value.is_null() {
                            continue;
                        }
                        let number = || *p.value.cast::<f64>();
                        let flag = || *p.value.cast::<i32>() != 0;
                        return Some(match (raw.tag, p.format) {
                            (1, DOUBLE) => Event::Position(number()),
                            (2, DOUBLE) => Event::Duration(number()),
                            (3, FLAG) => Event::Paused(flag()),
                            (4, FLAG) => Event::Ended(flag()),
                            (5, DOUBLE) => Event::Speed(number()),
                            (6, DOUBLE) => Event::Volume(number()),
                            (7, FLAG) => Event::Muted(flag()),
                            _ => continue,
                        });
                    }
                    _ => (),
                }
            }
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            (self.api.wakeup)(self.handle, None, null_mut());
            (self.api.destroy)(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::init_options;

    #[test]
    fn init_options_uses_auto_hwdec_surface_pool_and_toggles_flags() {
        let opts = init_options("42", true, "80", false);
        assert!(opts.contains(&("hwdec-extra-frames", "auto")));
        assert!(opts.contains(&("hwdec", "auto")));
        assert!(opts.contains(&("volume", "80")));
        assert!(opts.contains(&("mute", "no")));

        let sw = init_options("42", false, "0", true);
        assert!(sw.contains(&("hwdec-extra-frames", "auto")));
        assert!(sw.contains(&("hwdec", "no")));
        assert!(sw.contains(&("mute", "yes")));
    }
}
