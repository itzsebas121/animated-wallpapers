//! Notification area icon and its menu.
use crate::i18n::tr;
use crate::system::wide;
use std::cell::RefCell;
use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    Menu,
    Panel,
    Reload,
    Quit,
    Restore,
}
pub enum Action {
    Panel,
    Pause,
    Quit,
}

thread_local!(static QUEUE: RefCell<Vec<Notice>> = const { RefCell::new(Vec::new()) });
const MSG_ICON: u32 = WM_APP + 1;
/// The panel posts this when the configuration has changed.
pub const MSG_RELOAD: u32 = WM_APP + 2;

pub fn notices() -> Vec<Notice> {
    QUEUE.with(|c| std::mem::take(&mut *c.borrow_mut()))
}
pub fn notify(a: Notice) {
    QUEUE.with(|c| c.borrow_mut().push(a));
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        MSG_ICON if lp.0 as u32 == WM_RBUTTONUP => notify(Notice::Menu),
        MSG_ICON if lp.0 as u32 == WM_LBUTTONUP => notify(Notice::Panel),
        MSG_ICON => {}
        MSG_RELOAD => notify(Notice::Reload),
        WM_CLOSE | WM_ENDSESSION => notify(Notice::Quit),
        m if m >= 0xC000 && m == RegisterWindowMessageW(w!("TaskbarCreated")) => notify(Notice::Restore),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

pub struct Tray {
    pub window: HWND,
}

impl Tray {
    pub fn new() -> Result<Self> {
        unsafe {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: inst,
                lpszClassName: w!("AnimatedWallpapersTray"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!("AnimatedWallpapersTray"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                inst,
                None,
            )?;
            let b = Self { window };
            b.show();
            Ok(b)
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            ..Default::default()
        }
    }

    pub fn show(&self) {
        unsafe {
            let mut d = self.data();
            d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            d.uCallbackMessage = MSG_ICON;
            let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            d.hIcon = LoadIconW(inst, PCWSTR(1 as _)).unwrap_or_default();
            for (a, b) in d.szTip.iter_mut().zip(wide("Animated Wallpapers")) {
                *a = b;
            }
            let _ = Shell_NotifyIconW(NIM_ADD, &d);
        }
    }

    pub fn menu(&self, paused: bool) -> Option<Action> {
        unsafe {
            let m = CreatePopupMenu().ok()?;
            let item = |id: usize, t: &str, f: MENU_ITEM_FLAGS| {
                let _ = AppendMenuW(m, MF_STRING | f, id, &HSTRING::from(t));
            };
            item(1, tr("Open panel", "Abrir panel"), MF_ENABLED);
            item(2, tr("Pause", "Pausar"), if paused { MF_CHECKED } else { MF_UNCHECKED });
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
            item(3, tr("Quit", "Salir"), MF_ENABLED);
            let _ = SetMenuDefaultItem(m, 1, 0);
            let mut c = POINT::default();
            let _ = GetCursorPos(&mut c);
            let _ = SetForegroundWindow(self.window);
            let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, c.x, c.y, 0, self.window, None);
            let _ = DestroyMenu(m);
            match id.0 {
                1 => Some(Action::Panel),
                2 => Some(Action::Pause),
                3 => Some(Action::Quit),
                _ => None,
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyWindow(self.window);
        }
    }
}
