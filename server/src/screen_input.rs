//! Keyboard text and key-combo injection into a Bot's X11 virtual display (`screen.rs`).
//! Used by the mobile phone keyboard bar (`POST /api/bots/{id}/screen/input`) via `libX11` + `libXtst`.

/// Allowed named special keys from the mobile screen bar -> X11 keysym names.
pub fn normalize_key(key: &str) -> Option<&'static str> {
    match key.trim() {
        "Return" | "Enter" | "enter" => Some("Return"),
        "BackSpace" | "Backspace" | "backspace" => Some("BackSpace"),
        "Tab" | "tab" => Some("Tab"),
        "Escape" | "Esc" | "esc" | "escape" => Some("Escape"),
        "Left" | "ArrowLeft" => Some("Left"),
        "Right" | "ArrowRight" => Some("Right"),
        "Up" | "ArrowUp" => Some("Up"),
        "Down" | "ArrowDown" => Some("Down"),
        _ => None,
    }
}

#[cfg(unix)]
mod x11 {
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CString};
    use std::sync::{Mutex, OnceLock};

    struct Api {
        open: unsafe extern "C" fn(*const c_char) -> *mut c_void,
        close: unsafe extern "C" fn(*mut c_void) -> c_int,
        flush: unsafe extern "C" fn(*mut c_void) -> c_int,
        sync: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
        str_to_sym: unsafe extern "C" fn(*const c_char) -> c_ulong,
        sym_to_code: unsafe extern "C" fn(*mut c_void, c_ulong) -> c_uint,
        kb_sym: unsafe extern "C" fn(*mut c_void, c_uint, c_int, c_int) -> c_ulong,
        keycodes: unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_int,
        change_map: unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_ulong, c_int) -> c_int,
        fake_key: unsafe extern "C" fn(*mut c_void, c_uint, c_int, c_ulong) -> c_int,
    }

    unsafe impl Send for Api {}
    unsafe impl Sync for Api {}

    static API: OnceLock<Option<Api>> = OnceLock::new();
    static X_LOCK: Mutex<()> = Mutex::new(());

    unsafe fn sym<T>(lib: *mut c_void, name: &[u8]) -> Option<T> {
        let ptr = unsafe { libc::dlsym(lib, name.as_ptr().cast()) };
        if ptr.is_null() { None } else { Some(unsafe { std::mem::transmute_copy(&ptr) }) }
    }

    fn load() -> Option<&'static Api> {
        API.get_or_init(|| unsafe {
            let x11 = libc::dlopen(c"libX11.so.6".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            let xtst = libc::dlopen(c"libXtst.so.6".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if x11.is_null() || xtst.is_null() {
                return None;
            }
            Some(Api {
                open: sym(x11, b"XOpenDisplay\0")?,
                close: sym(x11, b"XCloseDisplay\0")?,
                flush: sym(x11, b"XFlush\0")?,
                sync: sym(x11, b"XSync\0")?,
                str_to_sym: sym(x11, b"XStringToKeysym\0")?,
                sym_to_code: sym(x11, b"XKeysymToKeycode\0")?,
                kb_sym: sym(x11, b"XkbKeycodeToKeysym\0")?,
                keycodes: sym(x11, b"XDisplayKeycodes\0")?,
                change_map: sym(x11, b"XChangeKeyboardMapping\0")?,
                fake_key: sym(xtst, b"XTestFakeKeyEvent\0")?,
            })
        })
        .as_ref()
    }

    fn tap(api: &Api, dpy: *mut c_void, kc: c_uint, shift_kc: Option<c_uint>) {
        unsafe {
            if let Some(skc) = shift_kc.filter(|&s| s != 0) {
                (api.fake_key)(dpy, skc, 1, 0);
            }
            (api.fake_key)(dpy, kc, 1, 0);
            (api.fake_key)(dpy, kc, 0, 0);
            if let Some(skc) = shift_kc.filter(|&s| s != 0) {
                (api.fake_key)(dpy, skc, 0, 0);
            }
        }
    }

    pub fn send(display: &str, text: Option<&str>, key: Option<&str>) -> Result<(), String> {
        let api = load().ok_or_else(|| "X11 typing libraries (libX11/libXtst) are not installed.".to_string())?;
        let dpy_c = CString::new(display).map_err(|_| "Invalid display".to_string())?;
        let _guard = X_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dpy = unsafe { (api.open)(dpy_c.as_ptr()) };
        if dpy.is_null() {
            return Err("Could not open the virtual screen display.".into());
        }
        unsafe {
            let shift_sym = (api.str_to_sym)(c"Shift_L".as_ptr());
            let shift_kc = if shift_sym != 0 { (api.sym_to_code)(dpy, shift_sym) } else { 0 };
            let mut min_kc = 8;
            let mut max_kc = 255;
            (api.keycodes)(dpy, &mut min_kc, &mut max_kc);
            let mut spare_kc: Option<c_uint> = None;
            for kc in (min_kc.max(8)..=max_kc).rev() {
                if (api.kb_sym)(dpy, kc as c_uint, 0, 0) == 0 && (api.kb_sym)(dpy, kc as c_uint, 0, 1) == 0 {
                    spare_kc = Some(kc as c_uint);
                    break;
                }
            }

            if let Some(txt) = text {
                for ch in txt.chars() {
                    if ch == '\0' {
                        continue;
                    }
                    let ks: c_ulong = match ch {
                        '\n' | '\r' => 0xFF0D,
                        '\t' => 0xFF09,
                        ' ' => 0x0020,
                        c if ('!'..='~').contains(&c) => c as c_ulong,
                        c => 0x0100_0000 | (c as c_ulong),
                    };
                    let kc = (api.sym_to_code)(dpy, ks);
                    if kc != 0 {
                        let lvl0 = (api.kb_sym)(dpy, kc, 0, 0);
                        let lvl1 = (api.kb_sym)(dpy, kc, 0, 1);
                        let need_shift = lvl0 != ks && lvl1 == ks;
                        tap(api, dpy, kc, need_shift.then_some(shift_kc));
                    } else if let Some(sk) = spare_kc {
                        let map = [ks, ks];
                        (api.change_map)(dpy, sk as c_int, 2, map.as_ptr(), 1);
                        (api.sync)(dpy, 0);
                        tap(api, dpy, sk, None);
                    }
                }
            }
            if let Some(k) = key {
                if let Ok(kc_str) = CString::new(k) {
                    let ks = (api.str_to_sym)(kc_str.as_ptr());
                    if ks != 0 {
                        let kc = (api.sym_to_code)(dpy, ks);
                        if kc != 0 {
                            tap(api, dpy, kc, None);
                        }
                    }
                }
            }
            (api.flush)(dpy);
            (api.close)(dpy);
        }
        Ok(())
    }
}

pub fn send(display: &str, text: Option<&str>, key: Option<&str>) -> Result<(), String> {
    let valid_key = match key {
        Some(k) if !k.trim().is_empty() => Some(normalize_key(k).ok_or_else(|| "Unsupported key.".to_string())?),
        _ => None,
    };
    #[cfg(unix)]
    {
        x11::send(display, text, valid_key)
    }
    #[cfg(not(unix))]
    {
        let _ = (display, text, valid_key);
        Err("Screen typing is only supported on Linux X11 servers.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_allowed_keys_and_rejects_unknown() {
        assert_eq!(normalize_key("Return"), Some("Return"));
        assert_eq!(normalize_key("Enter"), Some("Return"));
        assert_eq!(normalize_key("Backspace"), Some("BackSpace"));
        assert_eq!(normalize_key("Tab"), Some("Tab"));
        assert_eq!(normalize_key("Esc"), Some("Escape"));
        assert_eq!(normalize_key("ctrl+alt+del"), None);
    }
}
