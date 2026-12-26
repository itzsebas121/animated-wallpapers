//! The user's video folder and the saved configuration.
use crate::i18n::tr;
use crate::installer::data_dir;
use crate::logic::{is_valid_name, Config};
use crate::system::wide;
use std::path::{Path, PathBuf};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Shell::*;

pub fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r"Videos\Animated Wallpapers")
}

/// Video names in alphabetical order.
pub fn videos() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.is_file()
                && p.extension()
                    .is_some_and(|x| ["mp4", "m4v", "mov"].iter().any(|y| x.eq_ignore_ascii_case(y)))
        })
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_valid_name(n))
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

pub fn config() -> Config {
    Config::parse(&std::fs::read_to_string(data_dir().join("config.json")).unwrap_or_default())
}

pub fn save(c: &Config) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    // Written aside and renamed, so the player never reads a half-written file.
    let t = data_dir().join("config.tmp");
    std::fs::write(&t, serde_json::to_vec_pretty(c)?)?;
    std::fs::rename(t, data_dir().join("config.json"))
}

/// Copies a video into the library without overwriting any other.
pub fn import(source: &Path) -> std::io::Result<()> {
    let dir = folder();
    std::fs::create_dir_all(&dir)?;
    if source.parent() == Some(dir.as_path()) {
        return Ok(());
    }
    let base = source.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = source.extension().unwrap_or_default().to_string_lossy().into_owned();
    let target = (1..)
        .map(|n| if n == 1 { format!("{base}.{ext}") } else { format!("{base} {n}.{ext}") })
        .map(|n| dir.join(n))
        .find(|p| !p.exists())
        .ok_or(std::io::ErrorKind::AlreadyExists)?;
    std::fs::copy(source, target).map(|_| ())
}

/// Sends a library video to the Recycle Bin.
pub fn move_to_trash(name: &str) -> bool {
    if !is_valid_name(name) {
        return false;
    }
    // The API requires a double-null-terminated list.
    let mut path = wide(&folder().join(name).to_string_lossy());
    path.push(0);
    let mut o = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(path.as_ptr()),
        fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_SILENT.0 | FOF_NOERRORUI.0) as u16,
        ..Default::default()
    };
    unsafe { SHFileOperationW(&mut o) == 0 && !o.fAnyOperationsAborted.as_bool() }
}

pub fn pick_videos(parent: HWND) -> Vec<PathBuf> {
    let title = tr("Add videos to the library", "Añadir videos a la biblioteca");
    pick(parent, title, "Videos (MP4, MOV)\0*.mp4;*.m4v;*.mov\0", OFN_ALLOWMULTISELECT)
}

/// A program, shortcut or any other file for the dock.
pub fn pick_program(parent: HWND) -> Option<PathBuf> {
    let title = tr("Add a file to the dock", "Añadir un archivo al dock");
    // Without following shortcuts: they have their own name and icon.
    pick(parent, title, "*.*\0*.*\0", OFN_NODEREFERENCELINKS).into_iter().next()
}

/// Windows dialog to choose files.
fn pick(parent: HWND, title: &str, filter: &str, flags: OPEN_FILENAME_FLAGS) -> Vec<PathBuf> {
    let mut b = vec![0u16; 32 * 1024];
    let (filter, title) = (wide(filter), wide(title));
    let mut o = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: parent,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(b.as_mut_ptr()),
        nMaxFile: b.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER | flags,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut o) }.as_bool() {
        return vec![];
    }
    // One file: its full path. Several: the folder, then each name.
    let parts: Vec<String> = b.split(|c| *c == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy).collect();
    match parts.as_slice() {
        [one] => vec![one.into()],
        [dir, rest @ ..] => rest.iter().map(|n| Path::new(dir).join(n)).collect(),
        [] => vec![],
    }
}
