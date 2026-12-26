//! Installed apps: their names, icons and windows, and how to open them.
use crate::canvas::header;
use crate::system::from_wide;
use windows::core::{w, Result, BSTR, GUID, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow, PROPERTYKEY};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };

/// What Windows calls an entry of its own list of apps, or the path of a file as it is.
fn parsing(id: &str) -> HSTRING {
    if id.get(1..3) == Some(":\\") {
        id.into()
    } else {
        format!("shell:AppsFolder\\{id}").into()
    }
}

unsafe fn take(s: PWSTR) -> String {
    let t = s.to_string().unwrap_or_default();
    CoTaskMemFree(Some(s.0 as *const _));
    t
}

/// (id, name) of everything in the Start menu, by name.
pub fn installed() -> Result<Vec<(String, String)>> {
    let mut v = vec![];
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let (mut item, mut n) = ([None], 0);
            if list.Next(&mut item, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let [Some(item)] = item else { break };
            let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(|s| take(s));
            let id = item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(|s| take(s));
            if let (Ok(id), Ok(name)) = (id, name) {
                let n = name.to_lowercase();
                if !n.contains("uninstall") && !n.contains("desinstalar") {
                    v.push((id, name));
                }
            }
        }
    }
    v.sort_by_key(|a| a.1.to_lowercase());
    Ok(v)
}

/// Names of the apps pinned to the taskbar, to start the dock with something familiar.
pub fn pinned() -> Vec<String> {
    let dir = std::env::var("APPDATA").unwrap_or_default();
    let dir = std::path::Path::new(&dir).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    files.filter_map(|f| Some(f.path().file_stem()?.to_string_lossy().into_owned())).collect()
}

/// Icon of an app or file: premultiplied BGRA pixels, width and height.
pub fn icon(id: &str, size: i32) -> Result<(Vec<u8>, u32, u32)> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&parsing(id), None)?;
        let bitmap = item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY)?;
        let mut b = BITMAP::default();
        GetObjectW(bitmap, std::mem::size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut _));
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut info = BITMAPINFO { bmiHeader: header(w, h), ..Default::default() };
        let mut p = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let rows = GetDIBits(dc, bitmap, 0, h as u32, Some(p.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bitmap);
        if rows == 0 {
            return Err(E_FAIL.into());
        }
        // Old icons have no transparency at all.
        let opaque = p.as_chunks::<4>().0.iter().all(|c| c[3] == 0);
        for c in p.as_chunks_mut::<4>().0 {
            if opaque {
                c[3] = 255;
            }
            for i in 0..3 {
                c[i] = c[i].min(c[3]);
            }
        }
        Ok((p, w as u32, h as u32))
    }
}

/// The same icon as a .bmp file with transparency, for the panel.
pub fn icon_file(id: &str, size: i32) -> Result<Vec<u8>> {
    let (mut p, w, h) = icon(id, size)?;
    for c in p.as_chunks_mut::<4>().0 {
        for i in 0..3 {
            c[i] = (c[i] as u32 * 255 / (c[3] as u32).max(1)) as u8;
        }
    }
    let mut f = Vec::with_capacity(p.len() + 122);
    f.extend(b"BM");
    f.extend((p.len() as u32 + 122).to_le_bytes());
    f.extend([0; 4]);
    f.extend(122u32.to_le_bytes());
    // BITMAPV4HEADER: 32 bits per pixel with a mask for each channel.
    f.extend(108u32.to_le_bytes());
    f.extend((w as i32).to_le_bytes());
    f.extend((-(h as i32)).to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(32u16.to_le_bytes());
    for n in [3, p.len() as u32, 0, 0, 0, 0, 0xff0000, 0xff00, 0xff, 0xff000000, 0x73524742] {
        f.extend(n.to_le_bytes());
    }
    f.extend([0; 48]);
    f.extend(p);
    Ok(f)
}

/// Program behind an app, to recognize its windows. Empty if it is not known.
pub fn program(id: &str) -> String {
    if parsing(id) == *id {
        return id.to_lowercase();
    }
    unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(&parsing(id), None)
            .and_then(|i| i.GetString(&TARGET))
            .map(|s| take(s).to_lowercase())
            .unwrap_or_default()
    }
}

/// Opens it as the Start menu would. On another thread, because some take a while.
pub fn launch(id: &str) {
    let id = parsing(id);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(None, w!("open"), &id, None, None, SW_SHOWNORMAL);
    });
}

pub struct Open {
    pub window: HWND,
    program: String,
    id: String,
}

impl Open {
    pub fn belongs_to(&self, id: &str, program: &str) -> bool {
        self.id.eq_ignore_ascii_case(id) || (!program.is_empty() && self.program == program)
    }
}

/// The windows a taskbar would show, from front to back. It only asks Windows which program each one belongs to.
pub fn open() -> Vec<Open> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let list = &mut *(l.0 as *mut Vec<Open>);
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if !IsWindowVisible(h).as_bool() || owned || ex & WS_EX_TOOLWINDOW.0 != 0 || GetWindowTextLengthW(h) == 0 {
            return TRUE;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        let mut c = [0u16; 64];
        GetClassNameW(h, &mut c);
        let class = from_wide(&c);
        if cloaked != 0 || class == "Progman" {
            return TRUE;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let (mut program, mut id) = (String::new(), String::new());
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let (mut b, mut n) = ([0u16; 520], 520);
            if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok() {
                program = from_wide(&b).to_lowercase();
            }
            let (mut b, mut n) = ([0u16; 520], 520);
            if GetApplicationUserModelId(p, &mut n, PWSTR(b.as_mut_ptr())) == ERROR_SUCCESS {
                id = from_wide(&b);
            }
            let _ = CloseHandle(p);
        }
        // Older Store apps live inside a window that Windows lends them.
        if class == "ApplicationFrameWindow" {
            let store = SHGetPropertyStoreForWindow::<_, IPropertyStore>(h);
            id = store.and_then(|s| s.GetValue(&APP_ID)).and_then(|v| BSTR::try_from(&v)).unwrap_or_default().to_string();
        }
        list.push(Open { window: h, program, id });
        TRUE
    }
    let mut v: Vec<Open> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// Brings a window to the front, or minimizes it if it was already there.
pub fn activate(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        } else if GetForegroundWindow() == h {
            let _ = ShowWindowAsync(h, SW_MINIMIZE);
            return;
        }
        let _ = SetForegroundWindow(h);
    }
}
