//! Questions for Windows: screens, windows covering the desktop, power, time and load.
use crate::logic::{Hours, Rect};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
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
    covered: Covered,
    foreground: HWND,
}

#[derive(Default)]
pub struct Covered {
    /// Screens hidden by a window.
    pub hidden: Vec<bool>,
    /// Screens with something in full screen.
    pub full: Vec<bool>,
    /// The active window is in full screen: most likely a game.
    pub game: bool,
}

/// Only window positions and styles are read.
pub fn covered(screens: &[Screen]) -> Covered {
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
                b.covered.hidden[i] = true;
            }
            if !has_caption && r.covers(&p.area) {
                b.covered.full[i] = true;
                b.covered.game |= h == b.foreground;
            }
        }
        TRUE
    }
    let mut b = Search {
        screens,
        covered: Covered { hidden: vec![false; screens.len()], full: vec![false; screens.len()], game: false },
        foreground: unsafe { GetForegroundWindow() },
    };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut b as *mut _ as isize));
    }
    b.covered
}

fn taskbars() -> Vec<HWND> {
    let mut v = vec![];
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = HWND::default();
        while let Ok(h) = unsafe { FindWindowExW(None, last, class, PCWSTR::null()) } {
            v.push(h);
            last = h;
        }
    }
    v
}

/// Pixels of the taskbar that can be seen now at the bottom of a screen.
pub fn taskbar_height(area: &Rect) -> i32 {
    let inside = |r: &Rect| r.x >= area.x && r.x < area.x2 && r.y > area.y && r.y < area.y2 && r.width() > r.height();
    let seen = taskbars().into_iter().map(window_rect).filter(inside).map(|r| area.y2 - r.y).max().unwrap_or(0);
    // While hidden it leaves a couple of pixels on the screen.
    if seen > 4 {
        seen
    } else {
        0
    }
}

/// Makes the taskbar of every screen see-through, with its icons. 100 puts it back as it was.
pub fn set_taskbar_opacity(percent: u32) {
    let alpha = (percent.clamp(20, 100) * 255 / 100) as u8;
    for h in taskbars() {
        unsafe {
            let ex = GetWindowLongW(h, GWL_EXSTYLE);
            let layered = ex as u32 & WS_EX_LAYERED.0 != 0;
            let mut now = 255u8;
            if layered {
                let _ = GetLayeredWindowAttributes(h, None, Some(&mut now), None);
            }
            if now == alpha {
                continue;
            }
            if !layered {
                SetWindowLongW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as i32);
            }
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), alpha, LWA_ALPHA);
            if alpha == 255 {
                SetWindowLongW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as i32));
            }
        }
    }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// The time in the user's format, without AM/PM.
pub fn time(hours: Hours, seconds: bool) -> String {
    let mut b = [0u16; 32];
    let (flags, format) = match (hours, seconds) {
        // A format of its own does not accept flags.
        (Hours::H12, true) => (TIME_FORMAT_FLAGS(0), w!("h':'mm':'ss")),
        (Hours::H12, false) => (TIME_FORMAT_FLAGS(0), w!("h':'mm")),
        _ => {
            let mut f = TIME_NOTIMEMARKER;
            if hours == Hours::H24 {
                f.0 |= TIME_FORCE24HOURFORMAT.0;
            }
            if !seconds {
                f.0 |= TIME_NOSECONDS.0;
            }
            (f, PCWSTR::null())
        }
    };
    unsafe { GetTimeFormatEx(PCWSTR::null(), flags, None, format, Some(&mut b)) };
    from_wide(&b).trim().to_string()
}

/// Weekday, month and day in the user's language and order.
pub fn date() -> String {
    let part = |format: PCWSTR| {
        let mut b = [0u16; 80];
        unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, format, Some(&mut b), PCWSTR::null()) };
        from_wide(&b)
    };
    let mut order = [0u16; 80];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SMONTHDAY, Some(&mut order)) };
    format!("{}, {}", part(w!("dddd")), part(PCWSTR(order.as_ptr())))
}

/// Language and region that decide how dates are written, such as "es-EC".
pub fn locale() -> String {
    let mut b = [0u16; 85];
    unsafe { GetUserDefaultLocaleName(&mut b) };
    from_wide(&b)
}

/// Memory in use, as a %.
pub fn memory() -> u32 {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    m.dwMemoryLoad
}

/// Processor use between one call and the next.
#[derive(Default)]
pub struct Cpu {
    idle: u64,
    total: u64,
}

impl Cpu {
    pub fn usage(&mut self) -> u32 {
        let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)) }.is_err() {
            return 0;
        }
        let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        // Kernel time already includes idle time.
        let (idle, total) = (n(i), n(k) + n(u));
        let (di, dt) = (idle.saturating_sub(self.idle), total.saturating_sub(self.total));
        (self.idle, self.total) = (idle, total);
        (dt.saturating_sub(di) * 100).checked_div(dt).unwrap_or(0) as u32
    }
}
