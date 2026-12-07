//! The real computer (Windows): screen picture, mouse, keyboard, window list, and the banner with the Stop button.
//! Everything here is plain Win32. The safety rules live in `exec.rs` and `guard.rs`, not here.

use crate::client::{self, Shared};
use crate::config::Config;
use crate::image::Frame;
use crate::keys::K;
use crate::platform::{Platform, Win};
use std::sync::{Arc, Mutex, OnceLock};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, RECT, TRUE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Real;

// ---------------------------------------------------------------------------
// Input

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn vk_key(vk: u16, up: bool) -> INPUT {
    let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn unicode_key(unit: u16, up: bool) -> INPUT {
    let flags = KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn named_vk(n: &str) -> u16 {
    match n {
        "enter" => VK_RETURN.0,
        "tab" => VK_TAB.0,
        "esc" => VK_ESCAPE.0,
        "space" => VK_SPACE.0,
        "backspace" => VK_BACK.0,
        "delete" => VK_DELETE.0,
        "home" => VK_HOME.0,
        "end" => VK_END.0,
        "pageup" => VK_PRIOR.0,
        "pagedown" => VK_NEXT.0,
        "up" => VK_UP.0,
        "down" => VK_DOWN.0,
        "left" => VK_LEFT.0,
        "right" => VK_RIGHT.0,
        f if f.starts_with('f') => VK_F1.0 + f[1..].parse::<u16>().unwrap_or(1) - 1,
        _ => 0,
    }
}

impl Platform for Real {
    fn screen_size(&self) -> (u32, u32) {
        unsafe { (GetSystemMetrics(SM_CXSCREEN) as u32, GetSystemMetrics(SM_CYSCREEN) as u32) }
    }

    fn capture(&self) -> Result<Frame, String> {
        unsafe {
            let (w, h) = self.screen_size();
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
            let old = SelectObject(mem, bmp);
            let ok = BitBlt(mem, 0, 0, w as i32, h as i32, screen, 0, 0, SRCCOPY | CAPTUREBLT).is_ok();
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(mem, bmp, 0, h, Some(px.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
            SelectObject(mem, old);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            if !ok || lines == 0 {
                return Err("Couldn't take a picture of the screen (is the computer locked?).".into());
            }
            for p in px.chunks_exact_mut(4) {
                p.swap(0, 2); // BGRA -> RGBA
                p[3] = 255;
            }
            Ok(Frame { w, h, rgba: px })
        }
    }

    fn windows(&self) -> Vec<Win> {
        unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
            unsafe {
                let out = &mut *(lp.0 as *mut Vec<Win>);
                if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                    return TRUE;
                }
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
                if cloaked != 0 {
                    return TRUE;
                }
                // Click-through overlays (recorders, game bars) are not windows a person sees; skip them.
                if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
                    return TRUE;
                }
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r).is_err() || r.right <= r.left || r.bottom <= r.top {
                    return TRUE;
                }
                let mut buf = [0u16; 512];
                let n = GetWindowTextW(hwnd, &mut buf) as usize;
                let title = String::from_utf16_lossy(&buf[..n]);
                let mut class = [0u16; 64];
                let cn = GetClassNameW(hwnd, &mut class) as usize;
                if String::from_utf16_lossy(&class[..cn]) == "LaptopHelperBanner" {
                    return TRUE; // our own banner is not a window to protect or show
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let mut exe = String::new();
                if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut name = [0u16; 520];
                    let mut len = name.len() as u32;
                    if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut len).is_ok() {
                        let full = String::from_utf16_lossy(&name[..len as usize]);
                        exe = full.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                    }
                    let _ = windows::Win32::Foundation::CloseHandle(h);
                }
                out.push(Win { title, exe, class: String::from_utf16_lossy(&class[..cn]), rect: (r.left, r.top, r.right, r.bottom), foreground: GetForegroundWindow() == hwnd });
            }
            TRUE
        }
        let mut out: Vec<Win> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
        }
        out
    }

    fn move_to(&self, x: i32, y: i32) {
        unsafe {
            let _ = SetCursorPos(x, y);
        }
    }

    fn click(&self, x: i32, y: i32, button: &str) {
        self.move_to(x, y);
        let (down, up) = if button == "right" { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) };
        let times = if button == "double" { 2 } else { 1 };
        for _ in 0..times {
            send(&[mouse(down, 0), mouse(up, 0)]);
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
    }

    fn type_text(&self, text: &str) {
        for ch in text.chars() {
            if client::STOP.load(std::sync::atomic::Ordering::SeqCst) {
                return; // Stop was pressed: not one more character
            }
            if ch == '\n' {
                send(&[vk_key(VK_RETURN.0, false), vk_key(VK_RETURN.0, true)]);
            } else {
                let mut b = [0u16; 2];
                for u in ch.encode_utf16(&mut b) {
                    send(&[unicode_key(*u, false), unicode_key(*u, true)]);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
    }

    fn key(&self, combo: &[K]) {
        let mut down: Vec<u16> = Vec::new();
        for k in combo {
            let (vk, shift) = match k {
                K::Ctrl => (VK_CONTROL.0, false),
                K::Shift => (VK_SHIFT.0, false),
                K::Alt => (VK_MENU.0, false),
                K::Win => (VK_LWIN.0, false),
                K::Named(n) => (named_vk(n), false),
                K::Char(c) => {
                    let r = unsafe { VkKeyScanW(*c as u16) };
                    ((r & 0xff) as u16, (r >> 8) & 1 == 1 && !combo.contains(&K::Shift))
                }
            };
            if vk == 0 {
                continue;
            }
            if shift {
                send(&[vk_key(VK_SHIFT.0, false)]);
                down.push(VK_SHIFT.0);
            }
            send(&[vk_key(vk, false)]);
            down.push(vk);
        }
        for vk in down.into_iter().rev() {
            send(&[vk_key(vk, true)]);
        }
    }

    fn scroll(&self, x: i32, y: i32, amount: i32) {
        self.move_to(x, y);
        send(&[mouse(MOUSEEVENTF_WHEEL, -amount * 120)]);
    }

    fn open(&self, command: &str) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        // A program is started directly (no shell, so characters like & in a path mean nothing).
        // Only a web-style address (claude://) goes through Windows' own opener.
        let mut cmd = if command.contains("://") {
            let mut c = std::process::Command::new("rundll32.exe");
            c.args(["url.dll,FileProtocolHandler", command]);
            c
        } else {
            std::process::Command::new(command)
        };
        cmd.creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(|e| format!("Couldn't open it: {e}"))
    }
}

// ---------------------------------------------------------------------------
// The banner: always on top while a Bot is in control. Click it, or press Ctrl+Alt+End, to stop.

static UI: OnceLock<(Config, Arc<Shared>)> = OnceLock::new();
static TEXT: Mutex<String> = Mutex::new(String::new());
const TIMER: usize = 1;
const HOTKEY: i32 = 1;

fn stop_now() {
    if let Some((cfg, shared)) = UI.get() {
        let (cfg, shared) = (cfg.clone(), shared.clone());
        std::thread::spawn(move || client::send_stop(&cfg, &shared));
    }
}

unsafe extern "system" fn banner_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER => {
                let active = UI.get().and_then(|(_, s)| s.active.lock().unwrap().clone());
                match active {
                    Some(bot) => {
                        let all = UI.get().is_some_and(|(c, _)| c.see_all);
                        let text = format!("{bot} is controlling this computer{}.  Click here or press Ctrl+Alt+End to STOP", if all { " and can see everything" } else { "" });
                        let changed = {
                            let mut t = TEXT.lock().unwrap();
                            let c = *t != text;
                            *t = text;
                            c
                        };
                        if changed {
                            let _ = InvalidateRect(hwnd, None, TRUE);
                        }
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                    None => {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0x00ff_ffff));
                let mut text: Vec<u16> = TEXT.lock().unwrap().encode_utf16().collect();
                DrawTextW(dc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_HOTKEY => {
                stop_now();
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn banner_thread() {
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("LaptopHelperBanner");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(banner_proc),
            hInstance: inst.into(),
            lpszClassName: class,
            hbrBackground: CreateSolidBrush(COLORREF(0x0020_20b4)), // red (BGR)
            hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let (sw, _) = (GetSystemMetrics(SM_CXSCREEN), 0);
        let (bw, bh) = (960, 52);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            PCWSTR::null(),
            WS_POPUP,
            (sw - bw) / 2,
            8,
            bw,
            bh,
            None,
            None,
            inst,
            None,
        );
        let Ok(hwnd) = hwnd else { return };
        if RegisterHotKey(hwnd, HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_END.0 as u32).is_err() {
            eprintln!("Warning: Ctrl+Alt+End could not be registered (another program uses it). Click the red banner to stop.");
        }
        SetTimer(hwnd, TIMER, 250, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Starts the banner and runs the work loop on this thread.
/// Lets go of the console window (the helper started by Windows at sign-in has no use for one).
pub fn hide_console() {
    unsafe {
        let _ = windows::Win32::System::Console::FreeConsole();
    }
}

pub fn run(cfg: Config, shared: Arc<Shared>) {
    unsafe {
        // One helper at a time: a second one would answer for the first and hide which settings are in force.
        // After an update the old helper may still be closing, so wait for it a little before giving up.
        let mut tries = 0;
        loop {
            let mutex = windows::Win32::System::Threading::CreateMutexW(None, true, w!("LaptopHelperSingleInstance"));
            if mutex.is_ok() && windows::Win32::Foundation::GetLastError() != windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
                break;
            }
            tries += 1;
            if tries > 40 {
                eprintln!("Another helper is already running. Close its window first, or run: taskkill /F /IM laptop-helper*");
                std::process::exit(1);
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let _ = UI.set((cfg.clone(), shared.clone()));
    std::thread::spawn(banner_thread);
    crate::update::spawn(cfg.clone(), shared.clone());
    println!("Helper {} running. See-all is {}. A red banner shows while a Bot is in control. Stop: click it, or press Ctrl+Alt+End.", env!("CARGO_PKG_VERSION"), if cfg.see_all { "ON" } else { "off" });
    client::run(&Real, &cfg, &shared);
}
