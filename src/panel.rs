//! Settings window. It is a separate process, so closing it leaves nothing in memory.
use crate::i18n::{self, tr};
use crate::installer::{self, PANEL, TRAY};
use crate::logic::{is_valid_name, byte_range, Config};
use crate::{apps, canvas, library, system, tray};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};
use std::process::Command;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, WindowBuilder};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::{enums::HKEY_CURRENT_USER, RegKey};
use wry::http::{header, Request, Response};
use wry::{WebContext, WebViewBuilder};

type Body = Cow<'static, [u8]>;
/// Videos are served in chunks so they are never loaded whole into memory.
const CHUNK: u64 = 2 * 1024 * 1024;

fn serve(p: &Request<Vec<u8>>) -> Response<Body> {
    let path = p.uri().path();
    let asset = |kind: &str, c: &'static str| {
        Response::builder().header(header::CONTENT_TYPE, kind).body(Cow::Borrowed(c.as_bytes()))
    };
    let r = match path {
        "/" => asset("text/html; charset=utf-8", include_str!("../panel/index.html")),
        "/style.css" => asset("text/css; charset=utf-8", include_str!("../panel/style.css")),
        "/panel.js" => asset("text/javascript; charset=utf-8", include_str!("../panel/panel.js")),
        "/i18n.js" => asset("text/javascript; charset=utf-8", include_str!("../panel/i18n.js")),
        "/controls.js" => asset("text/javascript; charset=utf-8", include_str!("../panel/controls.js")),
        "/widgets.js" => asset("text/javascript; charset=utf-8", include_str!("../panel/widgets.js")),
        "/dock.js" => asset("text/javascript; charset=utf-8", include_str!("../panel/dock.js")),
        "/scenes.js" => asset("text/javascript; charset=utf-8", include_str!("../panel/scenes.js")),
        "/assets/scenes.json" => asset("application/json", include_str!("../assets/scenes.json")),
        "/assets/scenes.txt" => asset("text/plain; charset=utf-8", include_str!("../assets/scenes.txt")),
        _ if path.starts_with("/icon/") => match apps::icon_file(&decode(&path[6..]), 64) {
            Ok(f) => Response::builder().header(header::CONTENT_TYPE, "image/bmp").body(Cow::Owned(f)),
            Err(_) => Response::builder().status(404).body(Cow::Borrowed(&[][..])),
        },
        _ => match path.strip_prefix("/v/").and_then(|n| chunk(&decode(n), p)) {
            Some(r) => return r,
            None => Response::builder().status(404).body(Cow::Borrowed(&[][..])),
        },
    };
    r.unwrap_or_default()
}

fn chunk(name: &str, p: &Request<Vec<u8>>) -> Option<Response<Body>> {
    if !is_valid_name(name) {
        return None;
    }
    let mut f = std::fs::File::open(library::folder().join(name)).ok()?;
    let total = f.metadata().ok()?.len();
    let range = p.headers().get(header::RANGE).and_then(|v| v.to_str().ok()).unwrap_or("bytes=0-");
    let (a, b) = byte_range(range, total, CHUNK)?;
    let mut data = vec![0; (b - a + 1) as usize];
    f.seek(SeekFrom::Start(a)).ok()?;
    f.read_exact(&mut data).ok()?;
    Response::builder()
        .status(206)
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_RANGE, format!("bytes {a}-{b}/{total}"))
        .body(Cow::Owned(data))
        .ok()
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut r, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        r.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&r).into_owned()
}

/// Everything that can change outside the panel.
fn environment() -> Value {
    let dword = |path: &str, key: &str| {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(path).and_then(|k| k.get_value::<u32, _>(key)).ok()
    };
    let accent = dword(r"Software\Microsoft\Windows\DWM", "AccentColor")
        .map(|c| format!("#{:02x}{:02x}{:02x}", c & 255, c >> 8 & 255, c >> 16 & 255));
    let log = std::fs::read_to_string(installer::data_dir().join("log.txt")).unwrap_or_default();
    let videos: Vec<Value> = library::videos()
        .into_iter()
        .map(|n| json!({ "path": n, "name": n, "url": format!("v/{}", encode(&n)), "broken": log.contains(&format!("cannot play {n} ")) }))
        .collect();
    let screens: Vec<Value> = system::screens()
        .iter()
        .map(|p| {
            json!({ "id": p.name, "number": p.number(), "x": p.area.x, "y": p.area.y,
                "width": p.area.width(), "height": p.area.height(), "primary": p.primary })
        })
        .collect();
    // Changes when the player rotates the favorites.
    let version = std::fs::metadata(installer::data_dir().join("config.json"))
        .and_then(|m| m.modified())
        .map(|t| format!("{t:?}"))
        .unwrap_or_default();
    json!({ "version": version, "screens": screens, "videos": videos, "accent": accent,
        "running": installer::window(TRAY).is_some(),
        "light": dword(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(1) })
}

/// Environment plus the saved configuration.
fn state(mut e: Value) -> Value {
    let c = library::config();
    let p: Vec<_> = system::screens().iter().map(|p| (p.name.clone(), p.area.portrait())).collect();
    let settings = c.resolve(&p, &library::videos());
    if let Some(list) = e["screens"].as_array_mut() {
        for p in list {
            let Some(a) = settings.iter().find(|a| p["id"] == a.id.as_str()) else { continue };
            if let (Some(p), Ok(Value::Object(a))) = (p.as_object_mut(), serde_json::to_value(a)) {
                p.extend(a);
            }
        }
    }
    e["general"] = serde_json::to_value(&c.general).unwrap_or_default();
    e["dock"] = serde_json::to_value(&c.dock).unwrap_or_default();
    e["general"]["autostart"] = installer::starts_with_windows().into();
    e
}

/// Installed apps and fonts. Reading them takes a moment, so it is done on another thread.
fn catalog() -> Value {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let list = apps::installed().unwrap_or_default();
    let list: Vec<Value> = list.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect();
    json!({ "apps": list, "fonts": canvas::installed_fonts().unwrap_or_default(), "pinned": apps::pinned() })
}

fn reload_player() {
    if let Some(h) = installer::window(TRAY) {
        unsafe {
            let _ = PostMessageW(h, tray::MSG_RELOAD, WPARAM(0), LPARAM(0));
        }
    }
}

/// Handles an order from the panel. Returns a notice to show, if needed.
fn handle(m: &Value, parent: HWND) -> Result<Option<String>, Box<dyn std::error::Error>> {
    match m["order"].as_str().unwrap_or_default() {
        "save" => {
            let mut c = library::config();
            c.merge(serde_json::from_value::<Config>(m.clone())?);
            library::save(&c)?;
            if let Some(on) = m["general"]["autostart"].as_bool() {
                if on != installer::starts_with_windows() {
                    if on && !installer::is_installed() {
                        return Ok(Some(tr("Install the app to start it with Windows.", "Instala el programa para abrirlo con Windows.").into()));
                    }
                    installer::set_autostart(on)?;
                }
            }
            reload_player();
        }
        "add" => {
            let v = library::pick_videos(parent);
            for f in &v {
                library::import(f)?;
            }
            return Ok(match v.len() {
                0 => None,
                1 => Some(tr("Video added", "Video añadido").into()),
                n => Some(format!("{n} {}", tr("videos added", "videos añadidos"))),
            });
        }
        "remove" => {
            let ok = m["path"].as_str().is_some_and(library::move_to_trash);
            return Ok(Some(if ok { tr("Moved to the Recycle Bin", "Enviado a la papelera") } else { tr("The video could not be removed", "No se pudo quitar el video") }.into()));
        }
        "folder" => {
            std::fs::create_dir_all(library::folder())?;
            Command::new("explorer.exe").arg(library::folder()).spawn()?;
        }
        "engine" => {
            if m["start"].as_bool() == Some(true) {
                Command::new(std::env::current_exe()?).arg("--run").spawn()?;
                for _ in 0..30 {
                    if installer::window(TRAY).is_some() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            } else {
                installer::close(TRAY);
            }
        }
        _ => {}
    }
    Ok(None)
}

pub fn open() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(h) = installer::window(PANEL) {
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
        return Ok(());
    }
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Animated Wallpapers")
        .with_window_classname("AnimatedWallpapersPanel")
        .with_inner_size(LogicalSize::new(1120.0, 740.0))
        .with_min_inner_size(LogicalSize::new(860.0, 580.0))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_visible(false)
        .build(&event_loop)?;
    let (proxy, answers) = (event_loop.create_proxy(), event_loop.create_proxy());
    let mut context = WebContext::new(Some(installer::data_dir().join("panel")));
    let web = WebViewBuilder::with_web_context(&mut context)
        .with_initialization_script(&format!("window.LANG = '{}'; window.LOCALE = '{}';", i18n::code(), system::locale()))
        .with_custom_protocol("wallpapers".into(), |_, p| serve(&p))
        .with_ipc_handler(move |p: Request<String>| {
            let _ = proxy.send_event(p.into_body());
        })
        .with_navigation_handler(|u| u.starts_with("wallpapers://") || u.starts_with("http://wallpapers.localhost"))
        .with_background_color((25, 26, 25, 255))
        .with_url("wallpapers://localhost/")
        .build(&window)?;
    let parent = HWND(window.hwnd() as *mut _);
    let opened = Instant::now();
    let (mut last, mut visible) = (Value::Null, false);
    event_loop.run(move |event, _, control| {
        let _ = &context;
        *control = ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(2));
        let (mut send, mut own) = (false, false);
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                *control = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(t) => {
                if let Some(script) = t.strip_prefix("js:") {
                    let _ = web.evaluate_script(script);
                    return;
                }
                let m: Value = serde_json::from_str(&t).unwrap_or_default();
                if m["order"] == "catalog" {
                    let answers = answers.clone();
                    std::thread::spawn(move || {
                        let _ = answers.send_event(format!("js:receiveCatalog({})", catalog()));
                    });
                    return;
                }
                if m["order"] == "file" {
                    if let Some(f) = library::pick_program(parent) {
                        let name = f.file_stem().unwrap_or_default().to_string_lossy();
                        let _ = web.evaluate_script(&format!("addApp({})", json!({ "id": f, "name": name })));
                    }
                    return;
                }
                let notice = handle(&m, parent).unwrap_or_else(|e| Some(format!("{}: {e}", tr("Could not finish", "No se pudo completar"))));
                if let Some(a) = notice {
                    let _ = web.evaluate_script(&format!("notify({})", json!(a)));
                }
                own = m["order"] == "save";
                send = !own;
            }
            Event::NewEvents(tao::event::StartCause::ResumeTimeReached { .. }) => {}
            _ => return,
        }
        let e = environment();
        if own {
            last = e; // The panel already shows what it has just saved.
        } else if send || e != last {
            let _ = web.evaluate_script(&format!("receive({})", state(e.clone())));
            last = e;
        }
        if !visible && (send || opened.elapsed() > Duration::from_secs(4)) {
            visible = true;
            window.set_visible(true);
            window.set_focus();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_in_urls() {
        let n = "Neon tünnel 100%.mp4";
        assert_eq!(decode(&encode(n)), n);
        assert_eq!(decode("a%zz%"), "a%zz%");
    }
}
