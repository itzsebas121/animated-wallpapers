#![windows_subsystem = "windows"]

mod apps;
mod canvas;
mod dock;
mod tray;
mod library;
mod scenes;
mod i18n;
mod installer;
mod logic;
mod panel;
mod system;
mod wallpaper;
mod widgets;

use canvas::Canvas;
use dock::Dock;
use i18n::tr;
use tray::{Action, Notice, Tray};
use installer::TRAY;
use logic::{next_favorite, scene, Config};
use std::io::Write;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wallpaper::{Gpu, Wallpaper};
use widgets::Widgets;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;

type R<T> = Result<T, Box<dyn std::error::Error>>;

fn log(t: &str) {
    let f = installer::data_dir().join("log.txt");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        let _ = writeln!(f, "{t}");
    }
}

struct App {
    gpu: Gpu,
    wallpapers: Vec<Wallpaper>,
    widgets: Widgets,
    dock: Dock,
    screens: Vec<system::Screen>,
    config: Config,
    desktop: HWND,
    paused: bool,
    last_change: Instant,
}

impl App {
    fn new() -> R<Self> {
        let canvas = Rc::new(Canvas::new()?);
        let mut a = App {
            gpu: Gpu::new()?,
            wallpapers: vec![],
            widgets: Widgets::new(canvas.clone()),
            dock: Dock::new(canvas),
            screens: vec![],
            config: Config::default(),
            desktop: HWND::default(),
            paused: false,
            last_change: Instant::now(),
        };
        a.rebuild();
        Ok(a)
    }

    /// Creates the wallpapers of every screen again.
    fn rebuild(&mut self) {
        self.wallpapers.clear();
        self.screens = system::screens();
        self.desktop = system::progman();
        self.reload();
    }

    /// Applies the saved configuration, keeping the wallpapers whose source did not change.
    fn reload(&mut self) {
        if self.desktop.is_invalid() {
            return; // Explorer is restarting: try again in a second.
        }
        let _ = std::fs::remove_file(installer::data_dir().join("log.txt"));
        self.config = library::config();
        let p: Vec<_> = self.screens.iter().map(|p| (p.name.clone(), p.area.portrait())).collect();
        let settings = self.config.resolve(&p, &library::videos());
        let mut previous = std::mem::take(&mut self.wallpapers);
        for (p, a) in self.screens.iter().zip(&settings) {
            let Some(video) = a.video.as_ref().filter(|_| a.enabled).map(|v| match scene(v) {
                Some(_) => v.into(),
                None => library::folder().join(v),
            }) else {
                continue;
            };
            let same = |f: &Wallpaper| f.screen.name == p.name && f.video == video;
            if let Some(i) = previous.iter().position(same) {
                let mut f = previous.swap_remove(i);
                f.update(a.clone());
                self.wallpapers.push(f);
                continue;
            }
            match Wallpaper::new(&self.gpu, p.clone(), a.clone(), video) {
                Ok(f) => self.wallpapers.push(f),
                Err(e) => log(&format!("{}: {e}", p.name)),
            }
        }
        if let Err(e) = self.widgets.set(&self.screens, &settings) {
            log(&format!("widgets: {e}"));
        }
        if let Err(e) = self.dock.set(&self.screens, &self.config.dock) {
            log(&format!("dock: {e}"));
        }
    }

    /// Moves every screen to its next favorite and saves it.
    fn rotate(&mut self) {
        self.last_change = Instant::now();
        let videos = library::videos();
        let p: Vec<_> = self.screens.iter().map(|p| (p.name.clone(), p.area.portrait())).collect();
        let mut c = library::config();
        let mut a = c.resolve(&p, &videos);
        for x in &mut a {
            if let Some(v) = next_favorite(&c.general.favorites, &videos, x.video.as_deref()) {
                x.video = Some(v);
                x.position = 50;
            }
        }
        let (general, dock) = (c.general.clone(), c.dock.clone());
        c.merge(Config { screens: a, general, dock });
        if library::save(&c).is_ok() {
            self.reload();
        }
    }

    /// Once a second: decides what to pause and repairs whatever is needed.
    fn check(&mut self) {
        if self.gpu.lost() {
            self.wallpapers.clear();
            match Gpu::new() {
                Ok(g) => self.gpu = g,
                Err(_) => return,
            }
            self.rebuild();
        } else if self.desktop != system::progman()
            || self.desktop.is_invalid()
            || self.screens != system::screens()
            || self.wallpapers.iter().any(|f| !f.alive())
            || !self.widgets.alive()
        {
            self.rebuild();
        }
        let covered = system::covered(&self.screens);
        // Widgets stay on time even when the wallpapers are paused.
        if let Err(e) = self.widgets.tick(&self.screens, &covered.hidden) {
            log(&format!("widgets: {e}"));
        }
        self.dock.check(&self.screens, &covered.full, covered.game);
        let g = self.config.general.clone();
        system::set_taskbar_opacity(g.taskbar);
        let all = self.paused || (g.game && covered.game) || (g.battery && system::on_battery());
        if g.rotate > 0 && !all && self.last_change.elapsed() >= Duration::from_secs(g.rotate as u64 * 60) {
            self.rotate();
        }
        let (gpu, screens) = (&self.gpu, &self.screens);
        self.wallpapers.retain_mut(|f| {
            let i = screens.iter().position(|p| p.name == f.screen.name);
            let pause = all || (g.covered && i.is_some_and(|i| covered.hidden[i]));
            if let Err(e) = f.set_paused(gpu, pause) {
                log(&format!("{}: {e}", f.video.display()));
            }
            match f.error() {
                Some(c) => {
                    let n = f.video.file_name().unwrap_or_default().to_string_lossy();
                    log(&format!("cannot play {n} (code {c})"));
                    false
                }
                None => true,
            }
        });
    }

}

fn open_panel() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).arg("--panel").spawn();
    }
}

fn run() -> R<()> {
    let _single = unsafe { CreateMutexW(None, true, w!("AnimatedWallpapersPlayer"))? };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(());
    }
    std::fs::create_dir_all(installer::data_dir())?;
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL)? };
    let tray = Tray::new()?;
    let mut app = App::new()?;
    // On every new second of the clock, so the one on the desktop never skips any.
    let mut last_check: Option<u64> = None;
    'main: loop {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        if last_check != Some(now.as_secs()) {
            app.check();
            last_check = Some(now.as_secs());
        }
        if let Err(e) = app.dock.step() {
            log(&format!("dock: {e}"));
        }
        let App { wallpapers, gpu, .. } = &mut app;
        for f in wallpapers {
            if f.animated() {
                if let Err(e) = f.draw(gpu) {
                    log(&format!("drawing: {e}"));
                }
            }
        }
        let next_second = 1002 - now.subsec_millis();
        let wait = if app.wallpapers.iter().any(|f| f.animated()) { 8 } else { app.dock.wait().min(next_second) };
        unsafe {
            MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        for a in tray::notices() {
            match a {
                Notice::Quit => break 'main,
                Notice::Restore => tray.show(),
                Notice::Panel => open_panel(),
                Notice::Reload => {
                    app.reload();
                    last_check = None;
                }
                Notice::Menu => match tray.menu(app.paused) {
                    Some(Action::Quit) => break 'main,
                    Some(Action::Panel) => open_panel(),
                    Some(Action::Pause) => {
                        app.paused = !app.paused;
                        last_check = None;
                    }
                    None => {}
                },
            }
        }
    }
    system::set_taskbar_opacity(100);
    Ok(())
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let silent = std::env::args().any(|a| a == "--silent");
    let r = match std::env::args().nth(1).as_deref() {
        Some("--run") => run(),
        Some("--uninstall") => installer::uninstall(silent),
        Some("--panel") => panel::open(),
        Some("--close") => {
            installer::close(TRAY);
            Ok(())
        }
        _ if installer::is_installed() => std::env::current_exe()
            .and_then(|e| Command::new(e).arg("--run").spawn())
            .map_err(Into::into)
            .and_then(|_| panel::open()),
        _ => installer::install(silent),
    };
    if let Err(e) = r {
        log(&format!("ERROR {e}"));
        installer::message(&format!("{}:\n\n{e}", tr("Something went wrong", "Algo ha fallado")), MB_ICONERROR);
    }
}
