//! Per-user installation, with no administrator rights.
use crate::i18n::tr;
use crate::system::wide;
use std::error::Error;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::*;
use winreg::RegKey;

const NAME: &str = "Animated Wallpapers";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\AnimatedWallpapers";
const NO_CONSOLE: u32 = 0x0800_0000;
type R<T> = Result<T, Box<dyn Error>>;

fn env_dir(v: &str) -> PathBuf {
    std::env::var_os(v).map(PathBuf::from).unwrap_or_default()
}
pub fn program_path() -> PathBuf {
    env_dir("LOCALAPPDATA").join(r"Programs\AnimatedWallpapers\animated-wallpapers.exe")
}
pub fn data_dir() -> PathBuf {
    env_dir("LOCALAPPDATA").join("AnimatedWallpapers")
}
fn shortcut_path() -> PathBuf {
    env_dir("APPDATA").join(r"Microsoft\Windows\Start Menu\Programs\Animated Wallpapers.lnk")
}

pub fn is_installed() -> bool {
    let same_file = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    std::env::current_exe().is_ok_and(|e| same_file(&e, &program_path()))
}

pub fn starts_with_windows() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|k| k.get_value::<String, _>("AnimatedWallpapers"))
        .is_ok()
}

pub fn set_autostart(on: bool) -> std::io::Result<()> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    if on {
        k.set_value("AnimatedWallpapers", &format!("\"{}\" --run", program_path().display()))
    } else {
        match k.delete_value("AnimatedWallpapers") {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}

pub fn message(t: &str, icon: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(t), w!("Animated Wallpapers"), icon) }
}

pub const TRAY: PCWSTR = w!("AnimatedWallpapersTray");
pub const PANEL: PCWSTR = w!("AnimatedWallpapersPanel");

pub fn window(class: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowW(class, PCWSTR::null()).ok().filter(|h| !h.is_invalid()) }
}

/// Closes the running copy that owns that window, if any, and waits for its process to end.
pub fn close(class: PCWSTR) {
    let Some(h) = window(class) else { return };
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid);
        let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
        if let Ok(p) = process {
            WaitForSingleObject(p, 8000);
            let _ = CloseHandle(p);
        }
    }
}

/// Returns `Some(start with Windows)`, or `None` if cancelled.
fn ask() -> Option<bool> {
    let title = wide(tr("Animated Wallpapers Setup", "Instalador de Animated Wallpapers"));
    let heading = wide(tr("Bring every screen to life", "Pon un fondo animado en cada pantalla"));
    let body = wide(tr(
        "Installs for your user only, with no administrator rights.\n\nWallpapers pause while you play, when windows cover the screen, and on battery.",
        "Se instala solo para tu usuario, sin permisos de administrador.\n\nLos fondos se pausan al jugar, con ventanas que tapan la pantalla o con batería.",
    ));
    let checkbox = wide(tr("Start with Windows", "Iniciar con Windows"));
    let install = wide(tr("Install", "Instalar"));
    let buttons = [TASKDIALOG_BUTTON { nButtonID: 100, pszButtonText: PCWSTR(install.as_ptr()) }];
    let c = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_VERIFICATION_FLAG_CHECKED | TDF_ALLOW_DIALOG_CANCELLATION,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(heading.as_ptr()),
        pszContent: PCWSTR(body.as_ptr()),
        pszVerificationText: PCWSTR(checkbox.as_ptr()),
        cButtons: 1,
        pButtons: buttons.as_ptr(),
        ..Default::default()
    };
    let (mut button, mut checked) = (0i32, FALSE);
    unsafe { TaskDialogIndirect(&c, Some(&mut button), None, Some(&mut checked)).ok()? };
    (button == 100).then_some(checked.as_bool())
}

fn create_shortcut(exe: &Path) -> windows::core::Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe.as_os_str()))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(shortcut_path().as_os_str()), TRUE)
    }
}

/// Silent mode asks nothing and does not start with Windows.
pub fn install(silent: bool) -> R<()> {
    let Some(autostart) = (if silent { Some(false) } else { ask() }) else { return Ok(()) };
    close(PANEL);
    close(TRAY);
    let exe = program_path();
    std::fs::create_dir_all(exe.parent().ok_or("invalid path")?)?;
    std::fs::create_dir_all(data_dir())?;
    std::fs::copy(std::env::current_exe()?, &exe)?;
    create_shortcut(&exe)?;
    set_autostart(autostart)?;
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(UNINSTALL_KEY)?;
    k.set_value("DisplayName", &NAME)?;
    k.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
    k.set_value("Publisher", &NAME)?;
    k.set_value("DisplayIcon", &exe.display().to_string())?;
    k.set_value("InstallLocation", &exe.parent().unwrap_or(&exe).display().to_string())?;
    k.set_value("UninstallString", &format!("\"{}\" --uninstall", exe.display()))?;
    k.set_value("NoModify", &1u32)?;
    k.set_value("NoRepair", &1u32)?;
    // With no arguments it starts the wallpapers and opens the panel.
    Command::new(&exe).spawn()?;
    Ok(())
}

pub fn uninstall(silent: bool) -> R<()> {
    if !silent
        && message(
            tr("Uninstall Animated Wallpapers?\n\nYour videos are kept.", "¿Desinstalar Animated Wallpapers?\n\nTus videos no se borran."),
            MB_YESNO | MB_ICONQUESTION,
        ) != IDYES
    {
        return Ok(());
    }
    close(PANEL);
    close(TRAY);
    set_autostart(false)?;
    let _ = std::fs::remove_file(shortcut_path());
    for f in ["config.json", "log.txt"] {
        let _ = std::fs::remove_file(data_dir().join(f));
    }
    // Cache of the embedded browser used by the panel, which takes a moment to let go of its files.
    let cache = data_dir().join("panel");
    for _ in 0..20 {
        if std::fs::remove_dir_all(&cache).is_ok() || !cache.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let _ = std::fs::remove_dir(data_dir());
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(UNINSTALL_KEY);
    if !silent {
        message(tr("Animated Wallpapers was uninstalled.", "Animated Wallpapers se ha desinstalado."), MB_ICONINFORMATION);
    }
    if is_installed() {
        // A program cannot delete itself while running: only this file and its empty folder are removed.
        let exe = program_path();
        let dir = exe.parent().ok_or("invalid path")?;
        Command::new("cmd.exe")
            .raw_arg(format!(
                "/d /c \"ping -n 3 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"\"",
                exe.display(),
                dir.display()
            ))
            .current_dir(std::env::temp_dir())
            .creation_flags(NO_CONSOLE)
            .spawn()?;
    }
    Ok(())
}
