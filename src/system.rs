//! Questions for Windows: screens, windows covering the desktop, and power.
use crate::logic::Rect;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub area: Rect,
    pub work_area: Rect,
    pub primary: bool,
}

impl Screen {
    /// The same number Windows Settings shows.
    pub fn number(&self) -> u32 {
        self.name.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0)
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

fn rect(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, x2: r.right, y2: r.bottom }
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let list = &mut *(l.0 as *mut Vec<Screen>);
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO).as_bool() {
            list.push(Screen {
                name: from_wide(&i.szDevice),
                area: rect(i.monitorInfo.rcMonitor),
                work_area: rect(i.monitorInfo.rcWork),
                primary: i.monitorInfo.dwFlags & 1 != 0,
            });
        }
        TRUE
    }
    let mut v: Vec<Screen> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|p| (p.area.x, p.area.y));
    v
}

pub fn progman() -> HWND {
    unsafe { FindWindowW(w!("Progman"), PCWSTR::null()).unwrap_or_default() }
}

pub fn on_battery() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).is_ok() && s.ACLineStatus == 0 }
}

pub fn window_rect(h: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    rect(r)
}

struct Search<'a> {
    screens: &'a [Screen],
    covered: Vec<bool>,
    foreground: HWND,
    game: bool,
}

/// Which screens are covered, and whether the active window fills a whole screen.
/// Only window positions and styles are read; no other process is ever opened.
pub fn covered(screens: &[Screen]) -> (Vec<bool>, bool) {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let b = &mut *(l.0 as *mut Search);
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return TRUE;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        // Overlays (NVIDIA's, for example) do not cover anything.
        if ex & (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0) != 0 {
            return TRUE;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        if cloaked != 0 {
            return TRUE;
        }
        let mut c = [0u16; 64];
        GetClassNameW(h, &mut c);
        if matches!(
            from_wide(&c).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return TRUE;
        }
        let r = window_rect(h);
        let has_caption = GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        for (i, p) in b.screens.iter().enumerate() {
            if r.covers(&p.work_area) {
                b.covered[i] = true;
            }
            if h == b.foreground && !has_caption && r.covers(&p.area) {
                b.game = true;
            }
        }
        TRUE
    }
    let mut b = Search {
        screens,
        covered: vec![false; screens.len()],
        foreground: unsafe { GetForegroundWindow() },
        game: false,
    };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut b as *mut _ as isize));
    }
    (b.covered, b.game)
}
